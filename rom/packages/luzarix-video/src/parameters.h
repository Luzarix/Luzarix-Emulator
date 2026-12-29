// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// What Android can ask and set on a decoder: its format, profiles, picture size, colours. The set of members follows
// Android's own software decoders, so its player finds everything it looks for.
#pragma once

#include <SimpleC2Interface.h>

#include <memory>

#include "formats.h"
#include "link.h"

namespace luzarix::video {

class Parameters : public android::SimpleInterface<void>::BaseParams {
  public:
    Parameters(const std::shared_ptr<C2ReflectorHelper>& helper, const Format& format);

    // The size of the pictures from now on; the message for Android that it changed, or null when it did not.
    std::unique_ptr<C2Param> resize(uint32_t width, uint32_t height);
    // The colours of a picture whose stream said `picture`: what the app gave fills the gaps.
    std::shared_ptr<C2StreamColorAspectsInfo::output> colours(const PictureHeader& picture);

  private:
    void addSizes();
    void addProfiles(const Format& format);
    void addColours();

    std::shared_ptr<C2StreamProfileLevelInfo::input> mProfileLevel;
    std::shared_ptr<C2StreamPictureSizeInfo::output> mSize;
    std::shared_ptr<C2StreamMaxPictureSizeTuning::output> mMaxSize;
    std::shared_ptr<C2StreamMaxBufferSizeInfo::input> mMaxInputSize;
    std::shared_ptr<C2StreamColorInfo::output> mColorInfo;
    std::shared_ptr<C2StreamColorAspectsInfo::input> mCodedColours;
    std::shared_ptr<C2StreamColorAspectsTuning::output> mDefaultColours;
    std::shared_ptr<C2StreamColorAspectsInfo::output> mColours;
    std::shared_ptr<C2StreamPixelFormatInfo::output> mPixelFormat;
};

}  // namespace luzarix::video
