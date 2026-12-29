// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The policy of the image lets a camera HAL create, bind, listen, accept, read and write vsock sockets, and nothing
// else of them: no option is set here and no socket is shut down.
#include "link.h"

#include <android/log.h>
#include <errno.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

// After <sys/socket.h>: the kernel's header takes `sa_family_t` from it.
#include <linux/vm_sockets.h>

#include <mutex>

namespace luzcam {
namespace {

constexpr char kTag[] = "luzarix-camera";

std::mutex host_mutex;
int host = -1;

// Under `host_mutex`. A message that does not fit means that the host reads nothing: it is as good as gone, and its
// closed end is what the reader sees.
void Send(uint32_t told, uint32_t value) {
    if (host < 0) {
        return;
    }
    const uint32_t message[2] = {told, value};
    if (send(host, message, sizeof(message), MSG_NOSIGNAL | MSG_DONTWAIT) != sizeof(message)) {
        host = -1;
    }
}

bool Read(int connection, void* bytes, size_t size) {
    auto* at = static_cast<uint8_t*>(bytes);
    while (size > 0) {
        const ssize_t got = TEMP_FAILURE_RETRY(read(connection, at, size));
        if (got <= 0) {
            return false;
        }
        at += got;
        size -= static_cast<size_t>(got);
    }
    return true;
}

bool IsPicture(uint32_t width, uint32_t height) {
    return height > 0 && width <= kMaxSide && height <= kMaxSide && width % 2 == 0 && height % 2 == 0 &&
           Nv12Size(static_cast<int32_t>(width), static_cast<int32_t>(height)) <= kMaxPicture;
}

bool ReadPicture(int connection, Picture* buffer) {
    uint32_t header[4];
    if (!Read(connection, header, sizeof(header))) {
        return false;
    }
    const auto [magic, camera, width, height] = header;
    if (magic != kMagic || camera >= kCameras) {
        return false;
    }
    Feed& feed = Feed::Of(static_cast<Camera>(camera));
    if (width == 0) {
        feed.Clear();
        return true;
    }
    if (!IsPicture(width, height)) {
        return false;
    }
    buffer->width = static_cast<int32_t>(width);
    buffer->height = static_cast<int32_t>(height);
    buffer->bytes.resize(Nv12Size(buffer->width, buffer->height));
    if (!Read(connection, buffer->bytes.data(), buffer->bytes.size())) {
        return false;
    }
    feed.Put(buffer);
    return true;
}

int Listener() {
    const int listener = socket(AF_VSOCK, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (listener < 0) {
        return -1;
    }
    sockaddr_vm address = {};
    address.svm_family = AF_VSOCK;
    address.svm_port = kPort;
    address.svm_cid = VMADDR_CID_ANY;
    if (bind(listener, reinterpret_cast<sockaddr*>(&address), sizeof(address)) != 0 || listen(listener, 1) != 0) {
        close(listener);
        return -1;
    }
    return listener;
}

}  // namespace

void Tell(Told told, Camera camera) {
    std::lock_guard<std::mutex> lock(host_mutex);
    Send(static_cast<uint32_t>(told), static_cast<uint32_t>(camera));
}

void Serve(int connection) {
    {
        std::lock_guard<std::mutex> lock(host_mutex);
        host = connection;
        Send(static_cast<uint32_t>(Told::kHello), kProtocol);
    }
    for (const Camera camera : {Camera::kBack, Camera::kFront}) {
        if (Feed::Of(camera).IsOpen()) {
            Tell(Told::kOpened, camera);
        }
    }
    Picture buffer;
    while (ReadPicture(connection, &buffer)) {
    }
    {
        std::lock_guard<std::mutex> lock(host_mutex);
        host = -1;
    }
    for (const Camera camera : {Camera::kBack, Camera::kFront}) {
        Feed::Of(camera).Clear();
    }
}

void Listen() {
    int listener;
    while ((listener = Listener()) < 0) {
        __android_log_print(ANDROID_LOG_WARN, kTag, "vsock port %u: %s", kPort, strerror(errno));
        sleep(10);
    }
    for (;;) {
        sockaddr_vm peer = {};
        socklen_t size = sizeof(peer);
        const int connection = accept4(listener, reinterpret_cast<sockaddr*>(&peer), &size, SOCK_CLOEXEC);
        if (connection < 0) {
            sleep(1);
            continue;
        }
        // Only the host: not another program of the device.
        if (peer.svm_cid == VMADDR_CID_HOST) {
            __android_log_print(ANDROID_LOG_INFO, kTag, "the host is connected");
            Serve(connection);
        }
        close(connection);
    }
}

}  // namespace luzcam
