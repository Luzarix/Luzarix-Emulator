// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// A decoder as Android's Codec2 sees it. The work is done by a `Session` on the host.
#pragma once

#include <C2Component.h>

#include <memory>
#include <mutex>

#include "formats.h"
#include "parameters.h"
#include "session.h"

namespace luzarix::video {

class Component : public C2Component, public std::enable_shared_from_this<Component> {
  public:
    // Connects to the host at once, so that Android can take its own decoder instead: null when the host has none free.
    static std::shared_ptr<Component> open(const Format& format, c2_node_id_t id,
                                           const std::shared_ptr<Parameters>& parameters);
    ~Component() override;

    c2_status_t setListener_vb(const std::shared_ptr<Listener>& listener, c2_blocking_t mayBlock) override;
    c2_status_t queue_nb(std::list<std::unique_ptr<C2Work>>* const items) override;
    c2_status_t announce_nb(const std::vector<C2WorkOutline>& items) override;
    c2_status_t flush_sm(flush_mode_t mode, std::list<std::unique_ptr<C2Work>>* const flushed) override;
    c2_status_t drain_nb(drain_mode_t mode) override;
    c2_status_t start() override;
    c2_status_t stop() override;
    c2_status_t reset() override;
    c2_status_t release() override;
    std::shared_ptr<C2ComponentInterface> intf() override { return mInterface; }

  private:
    enum class State { kStopped, kRunning, kReleased };

    Component(const Format& format, c2_node_id_t id, const std::shared_ptr<Parameters>& parameters,
              std::unique_ptr<Link> link);
    std::shared_ptr<Session> running();
    c2_status_t leave(State next);

    const Format& mFormat;
    const std::shared_ptr<Parameters> mParameters;
    const std::shared_ptr<C2ComponentInterface> mInterface;

    std::mutex mMutex;
    State mState = State::kStopped;
    std::shared_ptr<Listener> mListener;
    std::shared_ptr<Session> mSession;
};

}  // namespace luzarix::video
