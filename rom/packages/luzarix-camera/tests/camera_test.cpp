// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Plays the camera HAL (`VideoFrameSource`: the same calls in the same order) and the host over a socket pair. A static
// program, so it runs on any Linux.
#include <fcntl.h>
#include <media/NdkMediaCodec.h>
#include <media/NdkMediaExtractor.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <unistd.h>

#include <chrono>
#include <thread>

#include "../src/feed.h"
#include "../src/link.h"

#define CHECK(condition)                                                        \
    do {                                                                        \
        if (!(condition)) {                                                     \
            fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition);     \
            exit(1);                                                            \
        }                                                                       \
    } while (0)

// The NDK has no static `liblog`.
extern "C" int __android_log_print(int, const char* tag, const char* format, ...) {
    return fprintf(stderr, "%s: %s\n", tag, format);
}

namespace {

// One opened camera, as the HAL holds it.
struct Session {
    explicit Session(const char* name) {
        const int fd = memfd_create("camera", 0);
        CHECK(write(fd, name, strlen(name)) == static_cast<ssize_t>(strlen(name)));
        extractor = AMediaExtractor_new();
        CHECK(AMediaExtractor_setDataSourceFd(extractor, fd, 0, strlen(name)) == AMEDIA_OK);
        close(fd);
        CHECK(AMediaExtractor_getTrackCount(extractor) == 1);
        AMediaFormat* format = AMediaExtractor_getTrackFormat(extractor, 0);
        const char* type = nullptr;
        CHECK(AMediaFormat_getString(format, AMEDIAFORMAT_KEY_MIME, &type) && strncmp(type, "video/", 6) == 0);
        CHECK(AMediaExtractor_selectTrack(extractor, 0) == AMEDIA_OK);
        codec = AMediaCodec_createDecoderByType(type);
        CHECK(codec != nullptr);
        AMediaFormat_setInt32(format, AMEDIAFORMAT_KEY_COLOR_FORMAT, 0x13);
        CHECK(AMediaCodec_configure(codec, format, nullptr, nullptr, 0) == AMEDIA_OK);
        AMediaFormat_delete(format);
        ReadFormat();
        CHECK(AMediaCodec_start(codec) == AMEDIA_OK);
    }
    ~Session() {
        AMediaCodec_stop(codec);
        AMediaCodec_delete(codec);
        AMediaExtractor_delete(extractor);
    }

    void ReadFormat() {
        AMediaFormat* format = AMediaCodec_getOutputFormat(codec);
        int32_t stride = 0, rows = 0, colour = 0;
        CHECK(AMediaFormat_getInt32(format, AMEDIAFORMAT_KEY_WIDTH, &width));
        CHECK(AMediaFormat_getInt32(format, AMEDIAFORMAT_KEY_HEIGHT, &height));
        CHECK(AMediaFormat_getInt32(format, AMEDIAFORMAT_KEY_STRIDE, &stride) && stride == width);
        CHECK(AMediaFormat_getInt32(format, AMEDIAFORMAT_KEY_SLICE_HEIGHT, &rows) && rows == height);
        CHECK(AMediaFormat_getInt32(format, AMEDIAFORMAT_KEY_COLOR_FORMAT, &colour) && colour == 21);
        AMediaFormat_delete(format);
    }

    // The first byte of the next picture.
    uint8_t Next() {
        for (;;) {
            CHECK(AMediaCodec_dequeueInputBuffer(codec, 0) < 0);
            AMediaCodecBufferInfo info = {};
            const ssize_t index = AMediaCodec_dequeueOutputBuffer(codec, &info, 1000);
            if (index == AMEDIACODEC_INFO_OUTPUT_FORMAT_CHANGED) {
                ReadFormat();
                continue;
            }
            CHECK(index == 0 && info.offset == 0 && info.flags == 0);
            CHECK(static_cast<size_t>(info.size) == luzcam::Nv12Size(width, height));
            size_t size = 0;
            const uint8_t* bytes = AMediaCodec_getOutputBuffer(codec, 0, &size);
            CHECK(size == static_cast<size_t>(info.size));
            const uint8_t first = bytes[0];
            CHECK(bytes[size - 1] != 0xff);
            AMediaCodec_releaseOutputBuffer(codec, 0, false);
            return first;
        }
    }

    // Until the picture starts with `byte`: it comes from another thread.
    void Await(uint8_t byte) {
        for (int i = 0; i < 2000; i++) {
            if (Next() == byte) {
                return;
            }
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
        }
        CHECK(!"the picture never came");
    }

    AMediaExtractor* extractor;
    AMediaCodec* codec;
    int32_t width = 0;
    int32_t height = 0;
};

struct Host {
    Host() {
        int ends[2];
        CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, ends) == 0);
        end = ends[0];
        guest = std::thread([fd = ends[1]] {
            luzcam::Serve(fd);
            close(fd);
        });
        Expect(luzcam::Told::kHello, 1);
    }
    ~Host() {
        if (end >= 0) {
            close(end);
        }
        guest.join();
    }
    void Expect(luzcam::Told told, uint32_t value) {
        uint32_t message[2] = {};
        CHECK(recv(end, message, sizeof(message), MSG_WAITALL) == sizeof(message));
        CHECK(message[0] == static_cast<uint32_t>(told) && message[1] == value);
    }
    void Header(uint32_t camera, uint32_t width, uint32_t height) {
        const uint32_t header[4] = {luzcam::kMagic, camera, width, height};
        CHECK(write(end, header, sizeof(header)) == sizeof(header));
    }
    void Picture(uint32_t camera, uint32_t width, uint32_t height, uint8_t byte) {
        Header(camera, width, height);
        const std::vector<uint8_t> bytes(luzcam::Nv12Size(width, height), byte);
        CHECK(send(end, bytes.data(), bytes.size(), 0) == static_cast<ssize_t>(bytes.size()));
    }

    int end;
    std::thread guest;
};

void WithoutHostTheTestPictureMoves() {
    Session session("back\n");
    session.Next();
    CHECK(session.width == 640 && session.height == 480);
    luzcam::Picture first, later;
    luzcam::DrawTestPicture(0, &first);
    luzcam::DrawTestPicture(1'000'000, &later);
    CHECK(first.bytes != later.bytes && first.bytes.size() == luzcam::Nv12Size(640, 480));
}

void PicturesFollowTheHost() {
    Host host;
    Session front("front\n");
    host.Expect(luzcam::Told::kOpened, 1);
    host.Picture(1, 320, 240, 7);
    front.Await(7);
    CHECK(front.width == 320 && front.height == 240);
    host.Expect(luzcam::Told::kNext, 1);
    CHECK(front.Next() == 7);  // a still picture stays, and is not asked for again
    host.Picture(1, 240, 320, 8);
    front.Await(8);
    CHECK(front.width == 240 && front.height == 320);
    host.Expect(luzcam::Told::kNext, 1);
    host.Header(1, 0, 0);
    front.Await(92);  // the first square of the test picture
    host.Picture(0, 320, 240, 9);
    CHECK(front.Next() == 92);  // the other camera's
}

void ASessionThatFollowsAnotherKeepsTheCameraOpen() {
    Host host;
    auto* before = new Session("back");
    host.Expect(luzcam::Told::kOpened, 0);
    auto* after = new Session("back");
    delete before;
    host.Picture(0, 320, 240, 5);
    after->Await(5);
    host.Expect(luzcam::Told::kNext, 0);
    delete after;
    host.Expect(luzcam::Told::kClosed, 0);
}

void AHostThatConnectsLateHearsWhatIsOpen() {
    Session session("back");
    {
        Host host;
        host.Expect(luzcam::Told::kOpened, 0);
        host.Picture(0, 320, 240, 6);
        session.Await(6);
    }
    session.Await(92);  // the host went
}

void ABrokenHostIsLeft() {
    for (const uint32_t width : {321u, 5000u}) {
        Host host;
        host.Header(0, width, 240);
        uint8_t byte;
        CHECK(recv(host.end, &byte, 1, 0) == 0);
    }
}

}  // namespace

int main() {
    WithoutHostTheTestPictureMoves();
    PicturesFollowTheHost();
    ASessionThatFollowsAnotherKeepsTheCameraOpen();
    AHostThatConnectsLateHearsWhatIsOpen();
    ABrokenHostIsLeft();
    puts("camera library: 5 tests passed");
    return 0;
}
