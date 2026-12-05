#-----------------------------------------------------------------------------------------------#
# Oracle: runs the C++ Effects plugin's effects on fixed inputs and writes their LED output as  #
# JSON, so the Rust ports can be compared exactly (crates/effects-core/tests/oracle.rs).        #
#                                                                                               #
#   qmake ORGB_EFFECTS=C:/orgb-effects oracle.pro && jom                                        #
#   oracle.exe ../../crates/effects-core/tests/fixtures/oracle_cases.json > oracle_out.json     #
#-----------------------------------------------------------------------------------------------#
QT       += core gui widgets
CONFIG   += console c++17
CONFIG   -= app_bundle
TARGET    = oracle

isEmpty(ORGB_EFFECTS): ORGB_EFFECTS = C:/orgb-effects
ROOT = $$ORGB_EFFECTS

# Effects compiled into the oracle (their static registerers make them constructible by name).
EFFECTS =                                                                                       \
    Breathing BreathingCircle Comet Fill GradientWave Marquee MotionPoint MovingPanes           \
    RainbowWave RotatingRainbow                                                                 \
    SpectrumCycling Swap Visor ZigZag Spiral Policing RandomMarquee RandomSpin CustomMarquee   \
    DoubleRotatingRainbow ColorWheel RadialRainbow Sequence MotionPoints Stack                  \
    Wavy SwirlCircles CrossingBeams RotatingBeam Clock                                          \
    Sunrise SmoothBlink CustomBlink CustomGradientWave FractalMotion Hypnotoad NoiseMap         \
    Mask BouncingBall                                                                           \
    AudioVUMeter AudioStar AudioSine AudioParty AudioSync AudioBubbles AudioVisualizer          \
    SwirlCirclesAudio

INCLUDEPATH +=                                                                                  \
    $$ROOT                                                                                      \
    $$ROOT/Effects                                                                              \
    $$ROOT/OpenRGB                                                                              \
    $$ROOT/OpenRGB/qt                                                                           \
    $$ROOT/OpenRGB/RGBController                                                                \
    $$ROOT/OpenRGB/dependencies/json                                                            \
    $$ROOT/Dependencies/SimplexNoise/src                                                        \
    $$ROOT/Audio                                                                                \
    $$ROOT/NowPlaying                                                                           \
    $$ROOT/Dependencies/chuck_fft                                                               \
    $$ROOT/Dependencies/ctkrangeslider                                                          \

SOURCES +=                                                                                      \
    oracle.cpp                                                                                  \
    oracle_stubs.cpp                                                                            \
    oracle_audio_stubs.cpp                                                                      \
    $$ROOT/Audio/AudioSignalProcessor.cpp                                                       \
    $$ROOT/Audio/AudioSettingsStruct.cpp                                                        \
    $$ROOT/Dependencies/chuck_fft/chuck_fft.c                                                   \
    $$ROOT/Dependencies/ctkrangeslider/ctkrangeslider.cpp                                       \
    $$ROOT/ColorUtils.cpp                                                                       \
    $$ROOT/ControllerZone.cpp                                                                   \
    $$ROOT/EffectListManager.cpp                                                                \
    $$ROOT/ColorPicker.cpp                                                                      \
    $$ROOT/ColorsPicker.cpp                                                                     \
    $$ROOT/QTooltipedSlider.cpp                                                                 \
    $$ROOT/OpenRGB/qt/hsv.cpp                                                                   \
    $$ROOT/Dependencies/SimplexNoise/src/SimplexNoise.cpp                                       \
    $$ROOT/OpenRGB/StringUtils.cpp                                                              \
    $$ROOT/OpenRGB/RGBController/RGBController.cpp                                              \
    $$ROOT/OpenRGB/RGBController/RGBController_Virtual.cpp                                      \

HEADERS +=                                                                                      \
    $$ROOT/Effects/RGBEffect.h                                                                  \
    $$ROOT/ColorPicker.h                                                                        \
    $$ROOT/ColorsPicker.h                                                                       \
    $$ROOT/QTooltipedSlider.h                                                                   \
    $$ROOT/Audio/AudioSettings.h                                                                \
    $$ROOT/NowPlaying/NowPlayingService.h                                                       \
    $$ROOT/Dependencies/ctkrangeslider/ctkrangeslider.h                                         \

FORMS +=                                                                                        \
    $$ROOT/ColorPicker.ui                                                                       \
    $$ROOT/ColorsPicker.ui                                                                      \

for(effect, EFFECTS) {
    INCLUDEPATH += $$ROOT/Effects/$$effect
    SOURCES     += $$files($$ROOT/Effects/$$effect/*.cpp)
    HEADERS     += $$files($$ROOT/Effects/$$effect/*.h)
    FORMS       += $$files($$ROOT/Effects/$$effect/*.ui)
}

win32:DEFINES += _CRT_SECURE_NO_WARNINGS _WINSOCK_DEPRECATED_NO_WARNINGS NOMINMAX
win32:QMAKE_CXXFLAGS += /utf-8 /bigobj
win32:QMAKE_LFLAGS += /MAP
# MSVC 18 at -O2 miscompiles Sunrise::GetColor (std::max over std::min temporaries loads the
# float as a pointer and crashes). x64 SSE maths is the same at every optimisation level.
win32 {
    QMAKE_CXXFLAGS_RELEASE -= -O2
    QMAKE_CXXFLAGS_RELEASE += -Od
}
