// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The work of one open decoder: Android's work items on their way to the host and back.
//
// Two threads: one sends units, one takes answers, because each side waits for the other when it is full. A work item waits in
// `mWaiting` from the moment its unit goes out until its answer comes or a flush takes it. The connection outlives a stop:
// opening another decoder may take longer than Android allows for a start.
#pragma once

#include <C2Work.h>

#include <condition_variable>
#include <deque>
#include <functional>
#include <list>
#include <map>
#include <memory>
#include <mutex>
#include <thread>
#include <vector>

#include "link.h"

namespace luzarix::video {

// An access unit as the host gets it. `keeper` holds the memory.
struct Unit {
    const uint8_t* data = nullptr;
    size_t size = 0;
    std::shared_ptr<void> keeper;
};

// What a session needs of Codec2.
class Outside {
  public:
    virtual ~Outside() = default;
    // Takes the access unit out of `work`; nothing in it when the work has none.
    virtual c2_status_t take(C2Work& work, Unit* unit) = 0;
    // Puts a picture into `worklet`. It may wait for a free buffer as long as `wanted` says so.
    virtual c2_status_t show(const PictureHeader& picture, const uint8_t* pixels, const std::function<bool()>& wanted,
                             C2Worklet* worklet) = 0;
    virtual void done(std::unique_ptr<C2Work> work) = 0;
    virtual void failed(c2_status_t error) = 0;
};

class Session : public std::enable_shared_from_this<Session> {
  public:
    // `setup`: parameter sets that come apart from the pictures belong to the stream.
    Session(std::unique_ptr<Link> link, bool setup) : mLink(std::move(link)), mSetup(setup) {}

    // The first time or after a stop.
    void start(std::shared_ptr<Outside> outside);
    // Drops all work. When it returns, nobody uses what `start` was given any more.
    void stop();
    // The connection is gone or the host gave up: a start needs another session.
    bool broken();
    void queue(std::list<std::unique_ptr<C2Work>>* items);
    void drain();
    // Everything that is not answered yet goes to `flushed`.
    void flush(std::list<std::unique_ptr<C2Work>>* flushed);
    // Stops, and ends both threads. Not to be called by one of them.
    void end();

  private:
    struct Waiting {
        std::unique_ptr<C2Work> work;
        // The end of the stream: the work is over when the host has given everything.
        bool last = false;
    };

    // What the sending thread does with one item of the queue.
    struct Step {
        bool flush = false;
        bool setup = false;
        Unit unit;
        uint64_t unitId = 0;
        int64_t time = 0;
        uint64_t drainId = 0;             // 0: no drain
        std::unique_ptr<C2Work> finished;  // needs no answer of the host
        c2_status_t status = C2_OK;
        std::weak_ptr<Outside> outside;  // not held while the host lets us wait
    };

    void sendAll();
    bool next(Step* step);
    void prepare(std::unique_ptr<C2Work> work, Step* step);
    void forget();
    bool send(const Step& step);

    void takeAll();
    bool takeOne(const Header& header);
    bool takePicture(const Header& header);
    void takeUntil(uint64_t id);
    std::unique_ptr<C2Work> finish(uint64_t id, bool shown);
    std::shared_ptr<Outside> outsideNow();
    void done(std::unique_ptr<C2Work> work);
    bool isWaiting(uint64_t id);
    void failed(c2_status_t error, const char* why);

    const std::unique_ptr<Link> mLink;
    const bool mSetup;

    std::mutex mMutex;
    std::shared_ptr<Outside> mOutside;  // while started
    std::condition_variable mMore;
    std::deque<std::unique_ptr<C2Work>> mQueue;  // an empty one is a drain without a work item
    std::map<uint64_t, Waiting> mWaiting;
    uint64_t mLastId = 0;
    bool mFlush = false;  // the host still has to hear of a flush
    bool mBroken = false;
    bool mOver = false;

    std::vector<std::vector<uint8_t>> mSetups;  // of the sending thread: what it sends again after a flush
    bool mSetupsEnd = false;                    // of the sending thread: pictures followed them
    std::vector<uint8_t> mPixels;               // of the receiving thread

    std::thread mSender;
    std::thread mReceiver;
};

}  // namespace luzarix::video
