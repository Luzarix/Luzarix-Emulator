// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
#include "component.h"

#include <C2PlatformSupport.h>
#include <SimpleC2Interface.h>
#include <hardware/gralloc.h>

#include <chrono>
#include <thread>
#include <utility>

#include "log.h"
#include "picture.h"

namespace luzarix::video {

namespace {

// The size a stream is opened with before anything is known of it; the stream has the last word.
constexpr uint32_t kUsualWidth = 1920;
constexpr uint32_t kUsualHeight = 1080;
constexpr auto kNextTry = std::chrono::milliseconds(2);  // when every buffer of the screen is in use

// The buffers, parameters and listener of a running component.
class Codec2Side : public Outside {
  public:
    Codec2Side(std::weak_ptr<C2Component> component, std::shared_ptr<C2Component::Listener> listener,
               std::shared_ptr<Parameters> parameters, std::shared_ptr<C2BlockPool> pool)
        : mComponent(std::move(component)), mListener(std::move(listener)), mParameters(std::move(parameters)),
          mPool(std::move(pool)) {}

    c2_status_t take(C2Work& work, Unit* unit) override;
    c2_status_t show(const PictureHeader& picture, const uint8_t* pixels, const std::function<bool()>& wanted,
                     C2Worklet* worklet) override;

    void done(std::unique_ptr<C2Work> work) override {
        const std::shared_ptr<C2Component> component = mComponent.lock();
        if (!component) return;
        std::list<std::unique_ptr<C2Work>> items;
        items.push_back(std::move(work));
        mListener->onWorkDone_nb(component, std::move(items));
    }

    void failed(c2_status_t error) override {
        const std::shared_ptr<C2Component> component = mComponent.lock();
        if (component) mListener->onError_nb(component, error);
    }

  private:
    const std::weak_ptr<C2Component> mComponent;
    const std::shared_ptr<C2Component::Listener> mListener;
    const std::shared_ptr<Parameters> mParameters;
    const std::shared_ptr<C2BlockPool> mPool;
};

c2_status_t Codec2Side::take(C2Work& work, Unit* unit) {
    std::vector<C2Param*> updates;
    for (const std::unique_ptr<C2Param>& update : work.input.configUpdate) {
        if (update) updates.push_back(update.get());
    }
    if (!updates.empty()) {
        std::vector<std::unique_ptr<C2SettingResult>> failures;
        mParameters->config(updates, C2_MAY_BLOCK, &failures);
    }
    // The memory goes back to the app as soon as the host has the unit.
    const std::vector<std::shared_ptr<C2Buffer>> buffers = std::exchange(work.input.buffers, {});
    if (buffers.empty() || !buffers.front()) return C2_OK;
    const std::vector<C2ConstLinearBlock> blocks = buffers.front()->data().linearBlocks();
    if (blocks.empty()) return C2_OK;
    struct Held {
        std::shared_ptr<C2Buffer> buffer;
        C2ReadView view;
    };
    const auto held = std::make_shared<Held>(Held{buffers.front(), blocks.front().map().get()});
    if (held->view.error() != C2_OK) return held->view.error();
    unit->data = held->view.data();
    unit->size = held->view.capacity();
    unit->keeper = held;
    return C2_OK;
}

c2_status_t Codec2Side::show(const PictureHeader& picture, const uint8_t* pixels, const std::function<bool()>& wanted,
                             C2Worklet* worklet) {
    const C2MemoryUsage usage = {C2MemoryUsage::CPU_READ, C2MemoryUsage::CPU_WRITE};
    std::shared_ptr<C2GraphicBlock> block;
    c2_status_t status;
    while ((status = mPool->fetchGraphicBlock(picture.width, picture.height, HAL_PIXEL_FORMAT_YCBCR_420_888, usage,
                                              &block)) == C2_BLOCKING) {
        if (!wanted()) return C2_CANCELED;
        std::this_thread::sleep_for(kNextTry);
    }
    if (status != C2_OK) return status;
    {
        C2GraphicView view = block->map().get();
        if (view.error() != C2_OK) return view.error();
        const C2PlanarLayout layout = view.layout();
        if (layout.type != C2PlanarLayout::TYPE_YUV || layout.numPlanes != 3) return C2_BAD_VALUE;
        copyPicture(pixels, picture.width, picture.height, layout, view.data());
    }
    if (std::unique_ptr<C2Param> size = mParameters->resize(picture.width, picture.height)) {
        worklet->output.configUpdate.push_back(std::move(size));
    }
    const std::shared_ptr<C2Buffer> buffer =
            C2Buffer::CreateGraphicBuffer(block->share(C2Rect(picture.width, picture.height), C2Fence()));
    buffer->setInfo(mParameters->colours(picture));
    worklet->output.buffers.push_back(buffer);
    return C2_OK;
}

// The pool Android chose for the pictures, usually the one of the app's surface.
c2_status_t outputPool(const std::shared_ptr<C2Component>& component, std::shared_ptr<C2BlockPool>* pool) {
    std::vector<std::unique_ptr<C2Param>> found;
    component->intf()->query_vb({}, {C2PortBlockPoolsTuning::output::PARAM_TYPE}, C2_DONT_BLOCK, &found);
    C2BlockPool::local_id_t id = C2BlockPool::BASIC_GRAPHIC;
    if (!found.empty()) {
        const auto* chosen = C2PortBlockPoolsTuning::output::From(found.front().get());
        if (chosen != nullptr && chosen->flexCount() > 0) id = chosen->m.values[0];
    }
    return android::GetCodec2BlockPool(id, component, pool);
}

}  // namespace

std::shared_ptr<Component> Component::open(const Format& format, c2_node_id_t id,
                                           const std::shared_ptr<Parameters>& parameters) {
    std::unique_ptr<Link> link = Link::open(format.code, kUsualWidth, kUsualHeight);
    if (!link) return nullptr;
    return std::shared_ptr<Component>(new Component(format, id, parameters, std::move(link)));
}

Component::Component(const Format& format, c2_node_id_t id, const std::shared_ptr<Parameters>& parameters,
                     std::unique_ptr<Link> link)
    : mFormat(format), mParameters(parameters),
      mInterface(std::make_shared<android::SimpleInterface<Parameters>>(format.component, id, parameters)),
      mSession(std::make_shared<Session>(std::move(link), format.setupIsNeeded)) {}

Component::~Component() {
    // Somebody who never called `release`; it may be the session's own thread, giving an answer.
    if (mSession) std::thread([session = std::move(mSession)] { session->end(); }).detach();
}

c2_status_t Component::setListener_vb(const std::shared_ptr<Listener>& listener, c2_blocking_t /*mayBlock*/) {
    const std::lock_guard held(mMutex);
    if (mState == State::kReleased || (mState == State::kRunning && listener)) return C2_BAD_STATE;
    mListener = listener;
    return C2_OK;
}

std::shared_ptr<Session> Component::running() {
    const std::lock_guard held(mMutex);
    return mState == State::kRunning ? mSession : nullptr;
}

c2_status_t Component::queue_nb(std::list<std::unique_ptr<C2Work>>* const items) {
    const std::shared_ptr<Session> session = running();
    if (!session) return C2_BAD_STATE;
    session->queue(items);
    return C2_OK;
}

c2_status_t Component::announce_nb(const std::vector<C2WorkOutline>& /*items*/) { return C2_OMITTED; }

c2_status_t Component::flush_sm(flush_mode_t /*mode*/, std::list<std::unique_ptr<C2Work>>* const flushed) {
    const std::shared_ptr<Session> session = running();
    if (!session) return C2_BAD_STATE;
    session->flush(flushed);
    return C2_OK;
}

c2_status_t Component::drain_nb(drain_mode_t mode) {
    if (mode == DRAIN_CHAIN) return C2_OMITTED;
    const std::shared_ptr<Session> session = running();
    if (!session) return C2_BAD_STATE;
    session->drain();
    return C2_OK;
}

c2_status_t Component::start() {
    const std::lock_guard held(mMutex);
    if (mState != State::kStopped || !mListener) return C2_BAD_STATE;
    if (mSession->broken()) {
        std::unique_ptr<Link> link = Link::open(mFormat.code, kUsualWidth, kUsualHeight);
        if (!link) return C2_NO_MEMORY;
        mSession->end();
        mSession = std::make_shared<Session>(std::move(link), mFormat.setupIsNeeded);
    }
    std::shared_ptr<C2BlockPool> pool;
    const c2_status_t status = outputPool(shared_from_this(), &pool);
    if (status != C2_OK) return status;
    mSession->start(std::make_shared<Codec2Side>(weak_from_this(), mListener, mParameters, std::move(pool)));
    mState = State::kRunning;
    return C2_OK;
}

c2_status_t Component::leave(State next) {
    std::shared_ptr<Session> session;
    {
        const std::lock_guard held(mMutex);
        if (mState == State::kReleased) return next == State::kReleased ? C2_OK : C2_BAD_STATE;
        mState = next;
        session = next == State::kReleased ? std::move(mSession) : mSession;
    }
    // Outside the lock: the session's threads may be asking this component something.
    if (next == State::kReleased) {
        session->end();
    } else {
        session->stop();
    }
    return C2_OK;
}

c2_status_t Component::stop() {
    return running() ? leave(State::kStopped) : C2_BAD_STATE;
}

c2_status_t Component::reset() { return leave(State::kStopped); }

c2_status_t Component::release() { return leave(State::kReleased); }

}  // namespace luzarix::video
