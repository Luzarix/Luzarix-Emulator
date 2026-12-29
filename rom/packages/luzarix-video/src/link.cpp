// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
#include "link.h"

#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/uio.h>
#include <unistd.h>

// After <sys/socket.h>, which it needs.
#include <linux/vm_sockets.h>

#include <algorithm>
#include <array>
#include <chrono>
#include <string>
#include <thread>

#include "log.h"

namespace luzarix::video {

namespace {

constexpr uint32_t kPort = 9904;
constexpr int kPatienceMs = 5000;                     // while an app opens a decoder: a graphics driver is loaded
constexpr auto kNextTry = std::chrono::milliseconds(100);  // the host's process may just be starting
constexpr uint64_t kReceiveBuffer = 4 << 20;  // more than a picture of 1080p: the host sends one without waiting
constexpr uint32_t kLongestText = 512;

struct Greeting {
    char magic[4];
    uint16_t version;
    uint16_t format;
    uint32_t width;
    uint32_t height;
};
static_assert(sizeof(Greeting) == 16);

struct Answer {
    char magic[4];
    uint16_t version;
    uint16_t status;  // 0: open
    uint32_t text;    // bytes that follow
    uint32_t reserved;
};
static_assert(sizeof(Answer) == 16);

constexpr char kMagic[4] = {'L', 'V', 'I', 'D'};
constexpr uint16_t kVersion = 1;

void setPatience(int socket, int milliseconds) {
    const timeval wait = {.tv_sec = milliseconds / 1000, .tv_usec = (milliseconds % 1000) * 1000};
    setsockopt(socket, SOL_SOCKET, SO_RCVTIMEO, &wait, sizeof wait);
}

// Connects without waiting longer than `patienceMs`.
bool reach(int socket, int patienceMs) {
    sockaddr_vm host = {};
    host.svm_family = AF_VSOCK;
    host.svm_port = kPort;
    host.svm_cid = VMADDR_CID_HOST;
    fcntl(socket, F_SETFL, O_NONBLOCK);
    if (connect(socket, reinterpret_cast<const sockaddr*>(&host), sizeof host) != 0) {
        if (errno != EINPROGRESS) return false;
        pollfd ready = {.fd = socket, .events = POLLOUT, .revents = 0};
        if (TEMP_FAILURE_RETRY(poll(&ready, 1, patienceMs)) != 1) {
            errno = ETIMEDOUT;
            return false;
        }
        int error = 0;
        socklen_t size = sizeof error;
        getsockopt(socket, SOL_SOCKET, SO_ERROR, &error, &size);
        errno = error;
        if (error != 0) return false;
    }
    return fcntl(socket, F_SETFL, 0) == 0;
}

// A connection to the host's port, tried again until `patienceMs` are over; -1 without one.
int connectWithin(int patienceMs) {
    const auto until = std::chrono::steady_clock::now() + std::chrono::milliseconds(patienceMs);
    for (;;) {
        const int made = socket(AF_VSOCK, SOCK_STREAM | SOCK_CLOEXEC, 0);
        if (made < 0) {
            LOGE("no vsock: %s", strerror(errno));
            return -1;
        }
        setsockopt(made, AF_VSOCK, SO_VM_SOCKETS_BUFFER_MAX_SIZE, &kReceiveBuffer, sizeof kReceiveBuffer);
        setsockopt(made, AF_VSOCK, SO_VM_SOCKETS_BUFFER_SIZE, &kReceiveBuffer, sizeof kReceiveBuffer);
        if (reach(made, patienceMs)) return made;
        const int error = errno;
        ::close(made);
        if (std::chrono::steady_clock::now() + kNextTry >= until) {
            LOGW("the host's decoder does not answer: %s", strerror(error));
            return -1;
        }
        std::this_thread::sleep_for(kNextTry);
    }
}

}  // namespace

std::string Link::formats(int patienceMs) {
    std::string said;
    const int socket = connectWithin(patienceMs);
    if (socket >= 0) greet(socket, 0, 0, 0, patienceMs, &said);
    return said;
}

std::unique_ptr<Link> Link::open(uint16_t format, uint32_t width, uint32_t height) {
    const int socket = connectWithin(kPatienceMs);
    if (socket < 0) return nullptr;
    std::string said;
    return greet(socket, format, width, height, kPatienceMs, &said);
}

std::unique_ptr<Link> Link::greet(int socket, uint16_t format, uint32_t width, uint32_t height, int patienceMs,
                                  std::string* said) {
    std::unique_ptr<Link> link(new Link(socket));
    Greeting greeting = {{}, kVersion, format, width, height};
    memcpy(greeting.magic, kMagic, sizeof kMagic);
    setPatience(socket, patienceMs);
    Answer answer;
    if (::send(socket, &greeting, sizeof greeting, MSG_NOSIGNAL) != sizeof greeting ||
        !link->receive(&answer, sizeof answer) || memcmp(answer.magic, kMagic, sizeof kMagic) != 0) {
        LOGW("the host's decoder did not answer in time");
        return nullptr;
    }
    std::string text(std::min(answer.text, kLongestText), '\0');
    if (!link->receive(text.data(), text.size())) return nullptr;
    if (answer.status != 0) {
        LOGW("the host does not decode this: %s", text.c_str());
        return nullptr;
    }
    *said = std::move(text);
    setPatience(socket, 0);
    return link;
}

Link::~Link() { ::close(mSocket); }

void Link::close() { shutdown(mSocket, SHUT_RDWR); }

bool Link::send(ToHost kind, uint8_t flags, uint64_t id, int64_t time, const uint8_t* data, size_t size) {
    Header header = {static_cast<uint8_t>(kind), flags, 0, static_cast<uint32_t>(size), id, time};
    std::array<iovec, 2> parts = {{{&header, sizeof header}, {const_cast<uint8_t*>(data), size}}};
    size_t first = 0;
    while (first < parts.size()) {
        msghdr message = {};
        message.msg_iov = &parts[first];
        message.msg_iovlen = parts.size() - first;
        ssize_t sent = TEMP_FAILURE_RETRY(sendmsg(mSocket, &message, MSG_NOSIGNAL));
        if (sent < 0) return false;
        for (; first < parts.size() && static_cast<size_t>(sent) >= parts[first].iov_len; ++first) {
            sent -= parts[first].iov_len;
        }
        if (first < parts.size()) {
            parts[first].iov_base = static_cast<uint8_t*>(parts[first].iov_base) + sent;
            parts[first].iov_len -= sent;
        }
    }
    return true;
}

bool Link::receive(void* to, size_t size) {
    auto* at = static_cast<uint8_t*>(to);
    while (size > 0) {
        const ssize_t got = TEMP_FAILURE_RETRY(recv(mSocket, at, size, 0));
        if (got <= 0) return false;
        at += got;
        size -= got;
    }
    return true;
}

bool Link::skip(size_t size) {
    std::array<uint8_t, 16384> unwanted;
    while (size > 0) {
        const size_t part = std::min(size, unwanted.size());
        if (!receive(unwanted.data(), part)) return false;
        size -= part;
    }
    return true;
}

}  // namespace luzarix::video
