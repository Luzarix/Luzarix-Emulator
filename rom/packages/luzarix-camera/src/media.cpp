// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The part of Android's media library (`libmediandk.so`) that the emulated camera HAL uses to play a video file as a
// camera (`VideoFrameSource` of `libgooglecamerahwl_impl.so`), served with the pictures of the host. The "file" of a
// camera holds its name; the type of its track carries the name on to the decoder.
#include <media/NdkMediaCodec.h>
#include <media/NdkMediaExtractor.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#include <new>
#include <thread>

#include "feed.h"
#include "link.h"

using luzcam::Camera;
using luzcam::Feed;
using luzcam::Picture;

namespace {

constexpr char kBackType[] = "video/luzarix-back";
constexpr char kFrontType[] = "video/luzarix-front";
constexpr int32_t kColourFormatNv12 = 21;  // COLOR_FormatYUV420SemiPlanar
constexpr uint8_t kNoInput = 0;

int64_t NowUs() {
    timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return now.tv_sec * 1'000'000LL + now.tv_nsec / 1000;
}

// The HAL loads this library when it starts: from then on the host can connect.
__attribute__((constructor)) void Start() {
#ifndef LUZCAM_TEST
    std::thread(luzcam::Listen).detach();
#endif
}

}  // namespace

struct AMediaFormat {
    const char* type;
    int32_t width;
    int32_t height;
};

struct AMediaExtractor {
    Camera camera = Camera::kBack;
};

struct AMediaCodec {
    explicit AMediaCodec(Camera camera) : feed(Feed::Of(camera)) {
        luzcam::DrawTestPicture(0, &picture);
        told_width = picture.width;
        told_height = picture.height;
        feed.Open();
    }
    ~AMediaCodec() { feed.Close(); }

    Feed& feed;
    Picture picture;
    // The size the HAL knows.
    int32_t told_width;
    int32_t told_height;
};

extern "C" {

const char* AMEDIAFORMAT_KEY_MIME = "mime";
const char* AMEDIAFORMAT_KEY_COLOR_FORMAT = "color-format";
const char* AMEDIAFORMAT_KEY_WIDTH = "width";
const char* AMEDIAFORMAT_KEY_HEIGHT = "height";
const char* AMEDIAFORMAT_KEY_STRIDE = "stride";
const char* AMEDIAFORMAT_KEY_SLICE_HEIGHT = "slice-height";

AMediaExtractor* AMediaExtractor_new() { return new (std::nothrow) AMediaExtractor(); }

media_status_t AMediaExtractor_delete(AMediaExtractor* extractor) {
    delete extractor;
    return AMEDIA_OK;
}

media_status_t AMediaExtractor_setDataSourceFd(AMediaExtractor* extractor, int fd, off64_t offset, off64_t) {
    char name[8] = {};
    if (TEMP_FAILURE_RETRY(pread64(fd, name, sizeof(name) - 1, offset)) <= 0) {
        return AMEDIA_ERROR_IO;
    }
    extractor->camera = strncmp(name, "front", 5) == 0 ? Camera::kFront : Camera::kBack;
    return AMEDIA_OK;
}

size_t AMediaExtractor_getTrackCount(AMediaExtractor*) { return 1; }

AMediaFormat* AMediaExtractor_getTrackFormat(AMediaExtractor* extractor, size_t) {
    const char* type = extractor->camera == Camera::kFront ? kFrontType : kBackType;
    return new (std::nothrow) AMediaFormat{type, 0, 0};
}

media_status_t AMediaExtractor_selectTrack(AMediaExtractor*, size_t) { return AMEDIA_OK; }
media_status_t AMediaExtractor_seekTo(AMediaExtractor*, int64_t, SeekMode) { return AMEDIA_OK; }
ssize_t AMediaExtractor_getSampleSize(AMediaExtractor*) { return -1; }
ssize_t AMediaExtractor_readSampleData(AMediaExtractor*, uint8_t*, size_t) { return -1; }
int64_t AMediaExtractor_getSampleTime(AMediaExtractor*) { return -1; }
bool AMediaExtractor_advance(AMediaExtractor*) { return false; }

media_status_t AMediaFormat_delete(AMediaFormat* format) {
    delete format;
    return AMEDIA_OK;
}

bool AMediaFormat_getString(AMediaFormat* format, const char* name, const char** out) {
    if (strcmp(name, AMEDIAFORMAT_KEY_MIME) != 0) {
        return false;
    }
    *out = format->type;
    return true;
}

bool AMediaFormat_getInt32(AMediaFormat* format, const char* name, int32_t* out) {
    if (strcmp(name, AMEDIAFORMAT_KEY_WIDTH) == 0 || strcmp(name, AMEDIAFORMAT_KEY_STRIDE) == 0) {
        *out = format->width;
    } else if (strcmp(name, AMEDIAFORMAT_KEY_HEIGHT) == 0 || strcmp(name, AMEDIAFORMAT_KEY_SLICE_HEIGHT) == 0) {
        *out = format->height;
    } else if (strcmp(name, AMEDIAFORMAT_KEY_COLOR_FORMAT) == 0) {
        *out = kColourFormatNv12;
    } else {
        return false;
    }
    return true;
}

// The HAL asks for a colour format; it takes the one of the output.
void AMediaFormat_setInt32(AMediaFormat*, const char*, int32_t) {}

AMediaCodec* AMediaCodec_createDecoderByType(const char* type) {
    if (strcmp(type, kBackType) != 0 && strcmp(type, kFrontType) != 0) {
        return nullptr;
    }
    return new (std::nothrow) AMediaCodec(strcmp(type, kFrontType) == 0 ? Camera::kFront : Camera::kBack);
}

media_status_t AMediaCodec_delete(AMediaCodec* codec) {
    delete codec;
    return AMEDIA_OK;
}

media_status_t AMediaCodec_configure(AMediaCodec*, const AMediaFormat*, ANativeWindow*, AMediaCrypto*, uint32_t) {
    return AMEDIA_OK;
}

media_status_t AMediaCodec_start(AMediaCodec*) { return AMEDIA_OK; }
media_status_t AMediaCodec_stop(AMediaCodec*) { return AMEDIA_OK; }
media_status_t AMediaCodec_flush(AMediaCodec*) { return AMEDIA_OK; }

AMediaFormat* AMediaCodec_getOutputFormat(AMediaCodec* codec) {
    return new (std::nothrow) AMediaFormat{"video/raw", codec->told_width, codec->told_height};
}

// Nothing is decoded: the HAL never gets a buffer to fill.
ssize_t AMediaCodec_dequeueInputBuffer(AMediaCodec*, int64_t) { return AMEDIACODEC_INFO_TRY_AGAIN_LATER; }

uint8_t* AMediaCodec_getInputBuffer(AMediaCodec*, size_t, size_t* size) {
    static uint8_t none = kNoInput;
    if (size != nullptr) {
        *size = 0;
    }
    return &none;
}

media_status_t AMediaCodec_queueInputBuffer(AMediaCodec*, size_t, off_t, size_t, uint64_t, uint32_t) {
    return AMEDIA_OK;
}

// The host's newest picture, or the one before while there is no newer one: the HAL sets the pace. A change of the
// size is told first, as by a decoder.
ssize_t AMediaCodec_dequeueOutputBuffer(AMediaCodec* codec, AMediaCodecBufferInfo* info, int64_t) {
    Picture& picture = codec->picture;
    if (!codec->feed.Take(&picture) && !codec->feed.IsHosted()) {
        luzcam::DrawTestPicture(NowUs(), &picture);
    }
    if (picture.width != codec->told_width || picture.height != codec->told_height) {
        codec->told_width = picture.width;
        codec->told_height = picture.height;
        return AMEDIACODEC_INFO_OUTPUT_FORMAT_CHANGED;
    }
    *info = {0, static_cast<int32_t>(picture.bytes.size()), NowUs(), 0};
    return 0;
}

uint8_t* AMediaCodec_getOutputBuffer(AMediaCodec* codec, size_t, size_t* size) {
    if (size != nullptr) {
        *size = codec->picture.bytes.size();
    }
    return codec->picture.bytes.data();
}

media_status_t AMediaCodec_releaseOutputBuffer(AMediaCodec*, size_t, bool) { return AMEDIA_OK; }

}  // extern "C"
