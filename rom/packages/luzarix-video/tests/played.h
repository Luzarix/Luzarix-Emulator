// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Both ends of a session, played by the tests: Android on one side, the host on the other.
#pragma once

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

#include <chrono>
#include <deque>
#include <string>
#include <thread>

#include "../src/link.h"
#include "../src/session.h"

#define CHECK(condition)                                                    \
    do {                                                                    \
        if (!(condition)) {                                                 \
            fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
            exit(1);                                                        \
        }                                                                   \
    } while (0)

namespace luzarix::video {

constexpr uint32_t kEnd = C2FrameData::FLAG_END_OF_STREAM;
constexpr uint32_t kConfig = C2FrameData::FLAG_CODEC_CONFIG;

inline void put(int socket, const void* data, size_t size) { CHECK(send(socket, data, size, MSG_NOSIGNAL) == ssize_t(size)); }

inline void get(int socket, void* data, size_t size) { CHECK(size == 0 || recv(socket, data, size, MSG_WAITALL) == ssize_t(size)); }

// The host's end of a connection.
class Host {
  public:
    explicit Host(int socket) : mSocket(socket) {}
    ~Host() { close(mSocket); }

    void answer(uint16_t status, const std::string& text) {
        uint8_t greeting[16];
        get(mSocket, greeting, sizeof greeting);
        CHECK(memcmp(greeting, "LVID\1\0", 6) == 0);
        const uint32_t size = text.size();
        uint8_t reply[16] = {'L', 'V', 'I', 'D', 1, 0, uint8_t(status), 0, uint8_t(size), uint8_t(size >> 8)};
        put(mSocket, reply, sizeof reply);
        put(mSocket, text.data(), text.size());
    }

    // The next message as `kind`, `flags`, id and bytes: "1:0:7:abc".
    std::string next(uint64_t* id = nullptr) {
        Header header;
        get(mSocket, &header, sizeof header);
        std::string bytes(header.size, '\0');
        get(mSocket, bytes.data(), bytes.size());
        if (id != nullptr) *id = header.id;
        return std::to_string(header.kind) + ":" + std::to_string(header.flags) + ":" + bytes;
    }

    void picture(uint64_t id, uint32_t width = 4, uint32_t height = 2, uint32_t size = 12) {
        say(ToGuest::kPicture, id, sizeof(PictureHeader) + size);
        const PictureHeader picture = {width, height, 2, 1, 3, 1, 0};
        put(mSocket, &picture, sizeof picture);
        put(mSocket, std::string(size, char('a' + id)).data(), size);
    }

    void say(ToGuest kind, uint64_t id, uint32_t size = 0) {
        const Header header = {uint8_t(kind), 0, 0, size, id, 0};
        put(mSocket, &header, sizeof header);
    }

  private:
    const int mSocket;
};

// What Android got: "7", "7+picture", "7-incomplete", "7-end".
struct Answers {
    std::mutex mutex;
    std::condition_variable more;
    std::deque<std::string> told;

    void add(std::string what) {
        const std::lock_guard held(mutex);
        told.push_back(std::move(what));
        more.notify_all();
    }

    std::string next() {
        std::unique_lock held(mutex);
        CHECK(more.wait_for(held, std::chrono::seconds(5), [this] { return !told.empty(); }));
        std::string first = std::move(told.front());
        told.pop_front();
        return first;
    }
};

class Android : public Outside {
  public:
    explicit Android(std::shared_ptr<Answers> answers) : mAnswers(std::move(answers)) {}

    c2_status_t take(C2Work& work, Unit* unit) override {
        const uint64_t index = work.input.ordinal.frameIndex.peekull();
        if (index == 99) return C2_CORRUPTED;
        if (index >= 50) return C2_OK;  // without an access unit
        const auto bytes = std::make_shared<std::string>("u" + std::to_string(index));
        unit->data = reinterpret_cast<const uint8_t*>(bytes->data());
        unit->size = bytes->size();
        unit->keeper = bytes;
        return C2_OK;
    }

    c2_status_t show(const PictureHeader& picture, const uint8_t* pixels, const std::function<bool()>& wanted,
                     C2Worklet* worklet) override {
        CHECK(picture.width == 4 && picture.height == 2 && picture.range == 2);
        if (pixels[0] == 'z') {  // no free buffer: until nobody wants the picture any more
            mAnswers->add("full");
            while (wanted()) std::this_thread::sleep_for(std::chrono::milliseconds(1));
            return C2_CANCELED;
        }
        worklet->output.buffers.push_back(nullptr);
        return C2_OK;
    }

    void done(std::unique_ptr<C2Work> work) override {
        CHECK(work->result == C2_OK && work->workletsProcessed == 1 && work->worklets.size() == 1);
        const C2FrameData& output = work->worklets.front()->output;
        CHECK(output.ordinal.frameIndex == work->input.ordinal.frameIndex);
        CHECK(output.ordinal.timestamp == work->input.ordinal.timestamp);
        std::string told = std::to_string(work->input.ordinal.frameIndex.peekull());
        if (!output.buffers.empty()) told += "+picture";
        if (output.flags & C2FrameData::FLAG_INCOMPLETE) told += "-incomplete";
        if (output.flags & C2FrameData::FLAG_END_OF_STREAM) told += "-end";
        mAnswers->add(told);
    }

    void failed(c2_status_t error) override { mAnswers->add("failed " + std::to_string(error)); }

  private:
    const std::shared_ptr<Answers> mAnswers;
};

// A session with the host played by the test.
struct Scene {
    explicit Scene(bool setup = true) {
        int ends[2];
        CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, ends) == 0);
        host = std::make_unique<Host>(ends[1]);
        std::thread answering([this] { host->answer(0, ""); });
        std::string said;
        std::unique_ptr<Link> link = Link::greet(ends[0], 1, 1920, 1080, 2000, &said);
        answering.join();
        CHECK(link != nullptr);
        session = std::make_shared<Session>(std::move(link), setup);
        session->start(std::make_shared<Android>(answers));
    }
    ~Scene() { session->end(); }

    void queue(uint64_t index, uint32_t flags = 0) {
        auto work = std::make_unique<C2Work>();
        work->input.flags = C2FrameData::flags_t(flags);
        work->input.ordinal.frameIndex = index;
        work->input.ordinal.timestamp = index * 33333;
        work->worklets.emplace_back(new C2Worklet);
        std::list<std::unique_ptr<C2Work>> items;
        items.push_back(std::move(work));
        session->queue(&items);
        CHECK(items.empty());
    }

    std::shared_ptr<Answers> answers = std::make_shared<Answers>();
    std::unique_ptr<Host> host;
    std::shared_ptr<Session> session;
};

}  // namespace luzarix::video
