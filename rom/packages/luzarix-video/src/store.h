// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The list of decoders the service offers to Android.
#pragma once

#include <C2Component.h>
#include <util/C2InterfaceHelper.h>

#include <atomic>
#include <map>
#include <memory>
#include <vector>

#include "formats.h"
#include "parameters.h"

namespace luzarix::video {

class Store : public C2ComponentStore {
  public:
    explicit Store(const std::vector<const Format*>& offered);

    C2String getName() const override { return "default"; }
    c2_status_t createComponent(C2String name, std::shared_ptr<C2Component>* const component) override;
    c2_status_t createInterface(C2String name, std::shared_ptr<C2ComponentInterface>* const interface) override;
    std::vector<std::shared_ptr<const C2Component::Traits>> listComponents() override;
    c2_status_t copyBuffer(std::shared_ptr<C2GraphicBuffer> from, std::shared_ptr<C2GraphicBuffer> to) override;
    c2_status_t query_sm(const std::vector<C2Param*>& stack, const std::vector<C2Param::Index>& heapIndices,
                         std::vector<std::unique_ptr<C2Param>>* const heap) const override;
    c2_status_t config_sm(const std::vector<C2Param*>& parameters,
                          std::vector<std::unique_ptr<C2SettingResult>>* const failures) override;
    std::shared_ptr<C2ParamReflector> getParamReflector() const override { return mReflector; }
    c2_status_t querySupportedParams_nb(std::vector<std::shared_ptr<C2ParamDescriptor>>* const found) const override;
    c2_status_t querySupportedValues_sm(std::vector<C2FieldSupportedValuesQuery>& fields) const override;

  private:
    // The memory the service's buffers come from, as Android asks a vendor's store for it.
    class Memory : public C2InterfaceHelper {
      public:
        explicit Memory(const std::shared_ptr<C2ReflectorHelper>& reflector);

      private:
        std::shared_ptr<C2StoreIonUsageInfo> mIon;
        std::shared_ptr<C2StoreDmaBufUsageInfo> mDmaBuf;
    };

    const Format* find(const C2String& name) const;

    const std::shared_ptr<C2ReflectorHelper> mReflector;
    Memory mMemory;
    const std::vector<const Format*> mOffered;
    std::atomic<c2_node_id_t> mLastId = 0;
};

}  // namespace luzarix::video
