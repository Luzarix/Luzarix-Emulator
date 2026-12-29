// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
#include "parameters.h"

#include <hardware/gralloc.h>

#include <algorithm>

namespace luzarix::video {

namespace {

constexpr uint32_t kSmallestInput = 2 * 1024 * 1024;
constexpr uint32_t kLargestInput = 16 * 1024 * 1024;  // the longest unit of `luzarix-video/1`

template <typename T>
C2R accept(bool /*mayBlock*/, C2InterfaceHelper::C2P<T>& /*me*/) {
    return C2R::Ok();
}

C2R setSize(bool /*mayBlock*/, const C2InterfaceHelper::C2P<C2StreamPictureSizeInfo::output>& old,
            C2InterfaceHelper::C2P<C2StreamPictureSizeInfo::output>& me) {
    C2R result = C2R::Ok();
    if (!me.F(me.v.width).supportsAtAll(me.v.width)) {
        result = result.plus(C2SettingResultBuilder::BadValue(me.F(me.v.width)));
        me.set().width = old.v.width;
    }
    if (!me.F(me.v.height).supportsAtAll(me.v.height)) {
        result = result.plus(C2SettingResultBuilder::BadValue(me.F(me.v.height)));
        me.set().height = old.v.height;
    }
    return result;
}

C2R setMaxSize(bool /*mayBlock*/, C2InterfaceHelper::C2P<C2StreamMaxPictureSizeTuning::output>& me,
               const C2InterfaceHelper::C2P<C2StreamPictureSizeInfo::output>& size) {
    me.set().width = std::min(std::max(me.v.width, size.v.width), kLongestSide);
    me.set().height = std::min(std::max(me.v.height, size.v.height), kLongestSide);
    return C2R::Ok();
}

// Half of the picture's own bytes: no useful stream has larger units.
C2R setMaxInput(bool /*mayBlock*/, C2InterfaceHelper::C2P<C2StreamMaxBufferSizeInfo::input>& me,
                const C2InterfaceHelper::C2P<C2StreamMaxPictureSizeTuning::output>& size) {
    const uint32_t blocks = ((size.v.width + 15) / 16) * ((size.v.height + 15) / 16);
    me.set().value = std::clamp(blocks * 192, kSmallestInput, kLargestInput);
    return C2R::Ok();
}

template <typename T>
C2R setColours(bool /*mayBlock*/, C2InterfaceHelper::C2P<T>& me) {
    me.set().range = std::min(me.v.range, C2Color::RANGE_OTHER);
    me.set().primaries = std::min(me.v.primaries, C2Color::PRIMARIES_OTHER);
    me.set().transfer = std::min(me.v.transfer, C2Color::TRANSFER_OTHER);
    me.set().matrix = std::min(me.v.matrix, C2Color::MATRIX_OTHER);
    return C2R::Ok();
}

C2R joinColours(bool /*mayBlock*/, C2InterfaceHelper::C2P<C2StreamColorAspectsInfo::output>& me,
                const C2InterfaceHelper::C2P<C2StreamColorAspectsTuning::output>& given,
                const C2InterfaceHelper::C2P<C2StreamColorAspectsInfo::input>& coded) {
    me.set().range = coded.v.range == C2Color::RANGE_UNSPECIFIED ? given.v.range : coded.v.range;
    me.set().primaries =
            coded.v.primaries == C2Color::PRIMARIES_UNSPECIFIED ? given.v.primaries : coded.v.primaries;
    me.set().transfer =
            coded.v.transfer == C2Color::TRANSFER_UNSPECIFIED ? given.v.transfer : coded.v.transfer;
    me.set().matrix = coded.v.matrix == C2Color::MATRIX_UNSPECIFIED ? given.v.matrix : coded.v.matrix;
    return C2R::Ok();
}

}  // namespace

Parameters::Parameters(const std::shared_ptr<C2ReflectorHelper>& helper, const Format& format)
    : BaseParams(helper, format.component, C2Component::KIND_DECODER, C2Component::DOMAIN_VIDEO, format.mediaType) {
    noPrivateBuffers();
    noInputReferences();
    noOutputReferences();
    noInputLatency();
    noTimeStretch();
    addParameter(DefineParam(mActualOutputDelay, C2_PARAMKEY_OUTPUT_DELAY)
                         .withConstValue(new C2PortActualDelayTuning::output(format.delay))
                         .build());
    addParameter(DefineParam(mAttrib, C2_PARAMKEY_COMPONENT_ATTRIBUTES)
                         .withConstValue(new C2ComponentAttributesSetting(C2Component::ATTRIB_IS_TEMPORAL))
                         .build());
    helper->addStructDescriptors<C2ChromaOffsetStruct>();
    addSizes();
    addProfiles(format);
    addColours();
}

void Parameters::addSizes() {
    addParameter(DefineParam(mSize, C2_PARAMKEY_PICTURE_SIZE)
                         .withDefault(new C2StreamPictureSizeInfo::output(0u, 320, 240))
                         .withFields({C2F(mSize, width).inRange(2, kLongestSide, 2),
                                      C2F(mSize, height).inRange(2, kLongestSide, 2)})
                         .withSetter(setSize)
                         .build());
    addParameter(DefineParam(mMaxSize, C2_PARAMKEY_MAX_PICTURE_SIZE)
                         .withDefault(new C2StreamMaxPictureSizeTuning::output(0u, 320, 240))
                         .withFields({C2F(mSize, width).inRange(2, kLongestSide, 2),
                                      C2F(mSize, height).inRange(2, kLongestSide, 2)})
                         .withSetter(setMaxSize, mSize)
                         .build());
    addParameter(DefineParam(mMaxInputSize, C2_PARAMKEY_INPUT_MAX_BUFFER_SIZE)
                         .withDefault(new C2StreamMaxBufferSizeInfo::input(0u, kSmallestInput))
                         .withFields({C2F(mMaxInputSize, value).any()})
                         .calculatedAs(setMaxInput, mMaxSize)
                         .build());
}

void Parameters::addProfiles(const Format& format) {
    addParameter(DefineParam(mProfileLevel, C2_PARAMKEY_PROFILE_LEVEL)
                         .withDefault(new C2StreamProfileLevelInfo::input(
                                 0u, static_cast<C2Config::profile_t>(format.profiles.front()),
                                 static_cast<C2Config::level_t>(format.levels.back())))
                         .withFields({C2F(mProfileLevel, profile).oneOf(format.profiles),
                                      C2F(mProfileLevel, level).oneOf(format.levels)})
                         .withSetter(accept<C2StreamProfileLevelInfo::input>)
                         .build());
}

void Parameters::addColours() {
    std::shared_ptr<C2StreamColorInfo::output> sampling = C2StreamColorInfo::output::AllocShared(
            {C2ChromaOffsetStruct::ITU_YUV_420_0()}, 0u, 8u /* bits */, C2Color::YUV_420);
    addParameter(DefineParam(mColorInfo, C2_PARAMKEY_CODED_COLOR_INFO).withConstValue(sampling).build());
    addParameter(DefineParam(mDefaultColours, C2_PARAMKEY_DEFAULT_COLOR_ASPECTS)
                         .withDefault(new C2StreamColorAspectsTuning::output(0u))
                         .withFields({C2F(mDefaultColours, range).inRange(C2Color::RANGE_UNSPECIFIED, C2Color::RANGE_OTHER),
                                      C2F(mDefaultColours, primaries).inRange(C2Color::PRIMARIES_UNSPECIFIED, C2Color::PRIMARIES_OTHER),
                                      C2F(mDefaultColours, transfer).inRange(C2Color::TRANSFER_UNSPECIFIED, C2Color::TRANSFER_OTHER),
                                      C2F(mDefaultColours, matrix).inRange(C2Color::MATRIX_UNSPECIFIED, C2Color::MATRIX_OTHER)})
                         .withSetter(setColours<C2StreamColorAspectsTuning::output>)
                         .build());
    addParameter(DefineParam(mCodedColours, C2_PARAMKEY_VUI_COLOR_ASPECTS)
                         .withDefault(new C2StreamColorAspectsInfo::input(0u))
                         .withFields({C2F(mCodedColours, range).inRange(C2Color::RANGE_UNSPECIFIED, C2Color::RANGE_OTHER),
                                      C2F(mCodedColours, primaries).inRange(C2Color::PRIMARIES_UNSPECIFIED, C2Color::PRIMARIES_OTHER),
                                      C2F(mCodedColours, transfer).inRange(C2Color::TRANSFER_UNSPECIFIED, C2Color::TRANSFER_OTHER),
                                      C2F(mCodedColours, matrix).inRange(C2Color::MATRIX_UNSPECIFIED, C2Color::MATRIX_OTHER)})
                         .withSetter(setColours<C2StreamColorAspectsInfo::input>)
                         .build());
    addParameter(DefineParam(mColours, C2_PARAMKEY_COLOR_ASPECTS)
                         .withDefault(new C2StreamColorAspectsInfo::output(0u))
                         .withFields({C2F(mColours, range).inRange(C2Color::RANGE_UNSPECIFIED, C2Color::RANGE_OTHER),
                                      C2F(mColours, primaries).inRange(C2Color::PRIMARIES_UNSPECIFIED, C2Color::PRIMARIES_OTHER),
                                      C2F(mColours, transfer).inRange(C2Color::TRANSFER_UNSPECIFIED, C2Color::TRANSFER_OTHER),
                                      C2F(mColours, matrix).inRange(C2Color::MATRIX_UNSPECIFIED, C2Color::MATRIX_OTHER)})
                         .withSetter(joinColours, mDefaultColours, mCodedColours)
                         .build());
    addParameter(DefineParam(mPixelFormat, C2_PARAMKEY_PIXEL_FORMAT)
                         .withConstValue(new C2StreamPixelFormatInfo::output(0u, HAL_PIXEL_FORMAT_YCBCR_420_888))
                         .build());
}

std::unique_ptr<C2Param> Parameters::resize(uint32_t width, uint32_t height) {
    {
        const Lock held = lock();
        if (mSize->width == width && mSize->height == height) return nullptr;
    }
    C2StreamPictureSizeInfo::output size(0u, width, height);
    std::vector<std::unique_ptr<C2SettingResult>> failures;
    config({&size}, C2_MAY_BLOCK, &failures);
    return C2Param::Copy(size);
}

std::shared_ptr<C2StreamColorAspectsInfo::output> Parameters::colours(const PictureHeader& picture) {
    C2StreamColorAspectsInfo::input said(
            0u, static_cast<C2Color::range_t>(picture.range), static_cast<C2Color::primaries_t>(picture.primaries),
            static_cast<C2Color::transfer_t>(picture.transfer), static_cast<C2Color::matrix_t>(picture.matrix));
    std::vector<std::unique_ptr<C2SettingResult>> failures;
    config({&said}, C2_MAY_BLOCK, &failures);
    const Lock held = lock();
    return mColours;
}

}  // namespace luzarix::video
