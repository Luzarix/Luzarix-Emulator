// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
#include "session.h"

#include <algorithm>
#include <chrono>
#include <utility>

#include "formats.h"
#include "log.h"

namespace luzarix::video {

namespace {

constexpr size_t kLongestText = 512;

bool has(const C2Work& work, C2FrameData::flags_t flag) { return (work.input.flags & flag) != 0; }

C2Worklet& outputOf(C2Work& work) {
    if (work.worklets.empty()) work.worklets.emplace_back(new C2Worklet);
    return *work.worklets.front();
}

// The work item with its answer, ready for Android. `worklet` holds the picture, if there is one.
std::unique_ptr<C2Work> answered(std::unique_ptr<C2Work> work, C2Worklet* worklet, uint32_t flags) {
    C2FrameData& output = outputOf(*work).output;
    output.flags = static_cast<C2FrameData::flags_t>(flags);
    output.buffers.clear();
    if (worklet != nullptr) {
        output.buffers = std::move(worklet->output.buffers);
        output.configUpdate = std::move(worklet->output.configUpdate);
    }
    output.ordinal = work->input.ordinal;
    work->workletsProcessed = 1;
    work->result = C2_OK;
    return work;
}

// The end of the stream is said once, with the last answer.
std::unique_ptr<C2Work> without(std::unique_ptr<C2Work> work) {
    const uint32_t flags = work->input.flags & C2FrameData::FLAG_END_OF_STREAM;
    return answered(std::move(work), nullptr, flags);
}

bool isSound(const PictureHeader& picture, uint32_t size) {
    if (picture.width == 0 || picture.height == 0 || picture.width % 2 != 0 || picture.height % 2 != 0) return false;
    if (picture.width > kLongestSide || picture.height > kLongestSide) return false;
    const uint32_t pixels = picture.width * picture.height;
    return pixels <= kMostPixels && size == sizeof picture + pixels / 2 * 3;
}

}  // namespace

void Session::start(std::shared_ptr<Outside> outside) {
    const std::lock_guard held(mMutex);
    mOutside = std::move(outside);
    mMore.notify_one();  // for what was queued before
    if (mSender.joinable()) return;
    mSender = std::thread([session = shared_from_this()] { session->sendAll(); });
    mReceiver = std::thread([session = shared_from_this()] { session->takeAll(); });
}

void Session::stop() {
    std::weak_ptr<Outside> used;
    {
        const std::lock_guard held(mMutex);
        forget();
        used = mOutside;
        mOutside.reset();
    }
    // A thread may be giving the last answer or waiting for a buffer that is not needed any more: milliseconds.
    while (!used.expired()) std::this_thread::sleep_for(std::chrono::milliseconds(1));
}

bool Session::broken() {
    const std::lock_guard held(mMutex);
    return mBroken;
}

void Session::queue(std::list<std::unique_ptr<C2Work>>* items) {
    const std::lock_guard held(mMutex);
    for (auto& work : *items) mQueue.push_back(std::move(work));
    items->clear();
    mMore.notify_one();
}

void Session::drain() {
    const std::lock_guard held(mMutex);
    mQueue.push_back(nullptr);
    mMore.notify_one();
}

void Session::flush(std::list<std::unique_ptr<C2Work>>* flushed) {
    const std::lock_guard held(mMutex);
    for (auto& [id, waiting] : mWaiting) flushed->push_back(std::move(waiting.work));
    for (auto& work : mQueue) {
        if (work) flushed->push_back(std::move(work));
    }
    forget();
}

void Session::forget() {
    mWaiting.clear();
    mQueue.clear();
    mFlush = true;
}

void Session::end() {
    stop();
    {
        const std::lock_guard held(mMutex);
        mOver = true;
        mMore.notify_one();
    }
    mLink->close();
    for (std::thread* thread : {&mSender, &mReceiver}) {
        if (thread->joinable()) thread->join();
    }
}

void Session::sendAll() {
    for (Step step; next(&step); step = Step()) {
        if (step.status != C2_OK) return failed(step.status, "an access unit cannot be read");
        // A connection that ended is noticed, and said, by the other thread.
        if (!send(step)) return;
        if (!step.finished) continue;
        if (const auto outside = step.outside.lock()) outside->done(std::move(step.finished));
    }
}

bool Session::next(Step* step) {
    std::unique_lock held(mMutex);
    mMore.wait(held, [this] { return mOver || (mOutside && !mQueue.empty()); });
    if (mOver) return false;
    std::unique_ptr<C2Work> work = std::move(mQueue.front());
    mQueue.pop_front();
    step->flush = std::exchange(mFlush, false);
    step->outside = mOutside;
    if (work) {
        prepare(std::move(work), step);
    } else {
        step->drainId = ++mLastId;
    }
    return true;
}

// Under the lock, so that a flush finds every work item either in the queue or among those that wait.
void Session::prepare(std::unique_ptr<C2Work> work, Step* step) {
    step->time = static_cast<int64_t>(work->input.ordinal.timestamp.peekull());
    step->setup = has(*work, C2FrameData::FLAG_CODEC_CONFIG);
    step->status = mOutside->take(*work, &step->unit);
    const bool last = has(*work, C2FrameData::FLAG_END_OF_STREAM) && !step->setup;
    if (step->setup || (step->unit.size == 0 && !last)) {
        step->finished = without(std::move(work));
        return;
    }
    if (step->unit.size > 0) step->unitId = ++mLastId;
    if (last) step->drainId = ++mLastId;
    const uint64_t id = step->unitId != 0 ? step->unitId : step->drainId;
    mWaiting[id] = {std::move(work), last};
}

bool Session::send(const Step& step) {
    if (step.flush) {
        if (!mLink->send(ToHost::kFlush, 0, 0, 0, nullptr, 0)) return false;
        for (const auto& setup : mSetups) {
            if (!mLink->send(ToHost::kUnit, kSetup, 0, 0, setup.data(), setup.size())) return false;
        }
    }
    const Unit& unit = step.unit;
    if (step.setup && mSetup && unit.size > 0) {
        if (std::exchange(mSetupsEnd, false)) mSetups.clear();
        mSetups.emplace_back(unit.data, unit.data + unit.size);
        if (!mLink->send(ToHost::kUnit, kSetup, 0, 0, unit.data, unit.size)) return false;
    }
    if (step.unitId != 0) {
        mSetupsEnd = true;
        if (!mLink->send(ToHost::kUnit, 0, step.unitId, step.time, unit.data, unit.size)) return false;
    }
    return step.drainId == 0 || mLink->send(ToHost::kDrain, 0, step.drainId, 0, nullptr, 0);
}

void Session::takeAll() {
    Header header;
    while (mLink->receive(&header, sizeof header)) {
        if (!takeOne(header)) return;
    }
    failed(C2_CORRUPTED, "the connection to the host ended");
}

bool Session::takeOne(const Header& header) {
    switch (static_cast<ToGuest>(header.kind)) {
        case ToGuest::kPicture:
            return takePicture(header);
        case ToGuest::kNoPicture:
            if (std::unique_ptr<C2Work> work = finish(header.id, false)) done(without(std::move(work)));
            return true;
        case ToGuest::kDrained:
            takeUntil(header.id);
            return true;
        case ToGuest::kFailed: {
            std::string why(std::min<size_t>(header.size, kLongestText), '\0');
            mLink->receive(why.data(), why.size());
            failed(C2_CORRUPTED, why.c_str());
            return false;
        }
    }
    failed(C2_CORRUPTED, "the host speaks another protocol");
    return false;
}

bool Session::takePicture(const Header& header) {
    PictureHeader picture;
    if (header.size < sizeof picture || !mLink->receive(&picture, sizeof picture)) return true;
    if (!isSound(picture, header.size)) {
        failed(C2_CORRUPTED, "the host sent a picture that cannot be");
        return false;
    }
    const size_t size = header.size - sizeof picture;
    if (!isWaiting(header.id)) {
        mLink->skip(size);
        return true;
    }
    mPixels.resize(size);
    if (!mLink->receive(mPixels.data(), size)) return true;
    const std::shared_ptr<Outside> outside = outsideNow();
    if (!outside) return true;
    C2Worklet worklet;
    const auto wanted = [this, &header] { return isWaiting(header.id); };
    const c2_status_t shown = outside->show(picture, mPixels.data(), wanted, &worklet);
    if (!wanted()) return true;
    if (shown != C2_OK) {
        failed(shown, "Android has no buffer for the picture");
        return false;
    }
    if (std::unique_ptr<C2Work> work = finish(header.id, true)) {
        // The end of the stream still waits for the host's word: the picture goes in a work item before it.
        const uint32_t flags = has(*work, C2FrameData::FLAG_END_OF_STREAM) ? C2FrameData::FLAG_INCOMPLETE : 0;
        outside->done(answered(std::move(work), &worklet, flags));
    }
    return true;
}

// Takes the work item `id` out of those that wait. The one at the end of the stream stays until the host has given
// everything: for its picture there is a copy.
std::unique_ptr<C2Work> Session::finish(uint64_t id, bool shown) {
    const std::lock_guard held(mMutex);
    const auto found = mWaiting.find(id);
    if (found == mWaiting.end()) return nullptr;
    if (!found->second.last) {
        std::unique_ptr<C2Work> work = std::move(found->second.work);
        mWaiting.erase(found);
        return work;
    }
    if (!shown) return nullptr;
    auto copy = std::make_unique<C2Work>();
    copy->input.flags = found->second.work->input.flags;
    copy->input.ordinal = found->second.work->input.ordinal;
    return copy;
}

// The host has given everything up to the drain `id`.
void Session::takeUntil(uint64_t id) {
    std::vector<std::unique_ptr<C2Work>> over;
    {
        const std::lock_guard held(mMutex);
        while (!mWaiting.empty() && mWaiting.begin()->first <= id) {
            over.push_back(std::move(mWaiting.extract(mWaiting.begin()).mapped().work));
        }
    }
    for (auto& work : over) done(without(std::move(work)));
}

std::shared_ptr<Outside> Session::outsideNow() {
    const std::lock_guard held(mMutex);
    return mOutside;
}

void Session::done(std::unique_ptr<C2Work> work) {
    if (const auto outside = outsideNow()) outside->done(std::move(work));
}

bool Session::isWaiting(uint64_t id) {
    const std::lock_guard held(mMutex);
    return mWaiting.count(id) != 0;
}

void Session::failed(c2_status_t error, const char* why) {
    {
        const std::lock_guard held(mMutex);
        mBroken = true;
        if (mOver) return;
    }
    LOGW("a video ends: %s", why);
    if (const auto outside = outsideNow()) outside->failed(error);
}

}  // namespace luzarix::video
