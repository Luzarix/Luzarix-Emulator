// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// One decoder of the host: a connection of `luzarix-video/1` (docs/video.md).
#pragma once

#include <cstddef>
#include <cstdint>
#include <memory>
#include <string>

namespace luzarix::video {

enum class ToHost : uint8_t { kUnit = 1, kDrain = 2, kFlush = 3 };
enum class ToGuest : uint8_t { kPicture = 1, kNoPicture = 2, kDrained = 3, kFailed = 4 };

// In front of everything after the greeting; little-endian, as both ends are.
struct Header {
    uint8_t kind;
    uint8_t flags;
    uint16_t reserved;
    uint32_t size;  // of what follows
    uint64_t id;
    int64_t time;
};
static_assert(sizeof(Header) == 24);

constexpr uint8_t kSetup = 1;  // flag of a unit: parameter sets, no picture

// In front of the pixels of a picture. The colour codes are Android's (`C2Color`), 0 is "not said".
struct PictureHeader {
    uint32_t width;
    uint32_t height;
    uint8_t range;
    uint8_t primaries;
    uint8_t transfer;
    uint8_t matrix;
    uint32_t reserved;
};
static_assert(sizeof(PictureHeader) == 16);

class Link {
  public:
    // The formats the host decodes (`avc,hevc`); empty when it has none or does not answer within `patienceMs`.
    static std::string formats(int patienceMs);
    // A decoder for `format`; null when the host has none free or does not answer in time. The reason is logged.
    static std::unique_ptr<Link> open(uint16_t format, uint32_t width, uint32_t height);
    // Over a connected socket: greets and waits for the answer, whose text goes to `said`.
    static std::unique_ptr<Link> greet(int socket, uint16_t format, uint32_t width, uint32_t height, int patienceMs,
                                       std::string* said);
    ~Link();

    Link(const Link&) = delete;
    Link& operator=(const Link&) = delete;

    // For one thread that sends and one that receives. False: the connection has ended.
    bool send(ToHost kind, uint8_t flags, uint64_t id, int64_t time, const uint8_t* data, size_t size);
    bool receive(void* to, size_t size);
    bool skip(size_t size);

    // Ends the connection; the other threads come back with false.
    void close();

  private:
    explicit Link(int socket) : mSocket(socket) {}

    int mSocket;
};

}  // namespace luzarix::video
