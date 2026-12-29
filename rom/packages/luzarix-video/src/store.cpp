// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
#include "store.h"

#include <cstring>

#include "component.h"

namespace luzarix::video {

namespace {

// Smaller comes first in Android's list. Its software decoders have 512.
constexpr C2Component::rank_t kBeforeSoftware = 128;
constexpr uint64_t kProcessor = uint64_t{C2MemoryUsage::CPU_READ} | uint64_t{C2MemoryUsage::CPU_WRITE};

C2R setIon(bool /*mayBlock*/, C2InterfaceHelper::C2P<C2StoreIonUsageInfo>& me) {
    me.set().heapMask = ~0;
    me.set().allocFlags = 0;
    me.set().minAlignment = 0;
    return C2R::Ok();
}

C2R setDmaBuf(bool /*mayBlock*/, C2InterfaceHelper::C2P<C2StoreDmaBufUsageInfo>& me) {
    strncpy(me.set().m.heapName, "system", me.v.flexCount());
    me.set().m.allocFlags = 0;
    return C2R::Ok();
}

}  // namespace

Store::Memory::Memory(const std::shared_ptr<C2ReflectorHelper>& reflector) : C2InterfaceHelper(reflector) {
    setDerivedInstance(this);
    addParameter(DefineParam(mIon, "ion-usage")
                         .withDefault(new C2StoreIonUsageInfo())
                         .withFields({C2F(mIon, usage).flags({kProcessor}),
                                      C2F(mIon, capacity).inRange(0, UINT32_MAX, 1024), C2F(mIon, heapMask).any(),
                                      C2F(mIon, allocFlags).flags({}), C2F(mIon, minAlignment).equalTo(0)})
                         .withSetter(setIon)
                         .build());
    addParameter(DefineParam(mDmaBuf, "dmabuf-usage")
                         .withDefault(C2StoreDmaBufUsageInfo::AllocShared(128))
                         .withFields({C2F(mDmaBuf, m.usage).flags({kProcessor}),
                                      C2F(mDmaBuf, m.capacity).inRange(0, UINT32_MAX, 1024),
                                      C2F(mDmaBuf, m.allocFlags).flags({}), C2F(mDmaBuf, m.heapName).any()})
                         .withSetter(setDmaBuf)
                         .build());
}

Store::Store(const std::vector<const Format*>& offered)
    : mReflector(std::make_shared<C2ReflectorHelper>()), mMemory(mReflector), mOffered(offered) {}

const Format* Store::find(const C2String& name) const {
    for (const Format* format : mOffered) {
        if (name == format->component) return format;
    }
    return nullptr;
}

c2_status_t Store::createComponent(C2String name, std::shared_ptr<C2Component>* const component) {
    component->reset();
    const Format* format = find(name);
    if (format == nullptr) return C2_NOT_FOUND;
    *component = Component::open(*format, ++mLastId, std::make_shared<Parameters>(mReflector, *format));
    return *component ? C2_OK : C2_NO_MEMORY;
}

c2_status_t Store::createInterface(C2String name, std::shared_ptr<C2ComponentInterface>* const interface) {
    interface->reset();
    const Format* format = find(name);
    if (format == nullptr) return C2_NOT_FOUND;
    *interface = std::make_shared<android::SimpleInterface<Parameters>>(
            format->component, ++mLastId, std::make_shared<Parameters>(mReflector, *format));
    return C2_OK;
}

std::vector<std::shared_ptr<const C2Component::Traits>> Store::listComponents() {
    std::vector<std::shared_ptr<const C2Component::Traits>> list;
    for (const Format* format : mOffered) {
        const auto traits = std::make_shared<C2Component::Traits>();
        traits->name = format->component;
        traits->domain = C2Component::DOMAIN_VIDEO;
        traits->kind = C2Component::KIND_DECODER;
        traits->mediaType = format->mediaType;
        traits->rank = kBeforeSoftware;
        list.push_back(traits);
    }
    return list;
}

c2_status_t Store::copyBuffer(std::shared_ptr<C2GraphicBuffer> /*from*/, std::shared_ptr<C2GraphicBuffer> /*to*/) {
    return C2_OMITTED;
}

c2_status_t Store::query_sm(const std::vector<C2Param*>& stack, const std::vector<C2Param::Index>& heapIndices,
                            std::vector<std::unique_ptr<C2Param>>* const heap) const {
    return mMemory.query(stack, heapIndices, C2_MAY_BLOCK, heap);
}

c2_status_t Store::config_sm(const std::vector<C2Param*>& parameters,
                             std::vector<std::unique_ptr<C2SettingResult>>* const failures) {
    return mMemory.config(parameters, C2_MAY_BLOCK, failures);
}

c2_status_t Store::querySupportedParams_nb(std::vector<std::shared_ptr<C2ParamDescriptor>>* const found) const {
    return mMemory.querySupportedParams(found);
}

c2_status_t Store::querySupportedValues_sm(std::vector<C2FieldSupportedValuesQuery>& fields) const {
    return mMemory.querySupportedValues(fields, C2_MAY_BLOCK);
}

}  // namespace luzarix::video
