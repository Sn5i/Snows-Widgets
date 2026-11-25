// Unit test for encoder_choice.h. Build and run:
//   cl /nologo /EHsc /std:c++17 encoder_choice_test.cpp && encoder_choice_test.exe
#include "encoder_choice.h"

#include <cstdio>
#include <cstring>

static int failures = 0;

static void expect(const char* label, const snow::EncoderChoice& choice, const char* expected) {
  const bool ok = (choice.id == nullptr && expected == nullptr) ||
                  (choice.id != nullptr && expected != nullptr && std::strcmp(choice.id, expected) == 0);
  std::printf("%s %-46s -> %s\n", ok ? "PASS" : "FAIL", label, choice.id ? choice.id : "(none)");
  if (!ok) ++failures;
}

int main() {
  using namespace snow;
  const std::set<std::string> amd_desktop{"h264_texture_amf", "h264_fallback_amf", "obs_x264"};
  const std::set<std::string> nvidia_desktop{"obs_nvenc_h264_tex", "obs_nvenc_h264_cuda", "obs_x264"};
  const std::set<std::string> intel_nvidia_laptop{"obs_qsv11_v2", "obs_nvenc_h264_cuda", "obs_nvenc_h264_tex", "obs_x264"};
  const std::set<std::string> intel_only{"obs_qsv11_v2", "obs_x264"};
  const std::set<std::string> no_hardware{"obs_x264"};

  expect("AMD desktop keeps AMF texture (unchanged)", choose_video_encoder(VENDOR_AMD, amd_desktop), "h264_texture_amf");
  expect("NVIDIA desktop uses NVENC texture", choose_video_encoder(VENDOR_NVIDIA, nvidia_desktop), "obs_nvenc_h264_tex");
  expect("Intel+NVIDIA laptop uses QuickSync on iGPU", choose_video_encoder(VENDOR_INTEL, intel_nvidia_laptop), "obs_qsv11_v2");
  expect("Intel+NVIDIA laptop without QSV uses CUDA", choose_video_encoder(VENDOR_INTEL, {"obs_nvenc_h264_cuda", "obs_x264"}), "obs_nvenc_h264_cuda");
  expect("Intel-only PC uses QuickSync", choose_video_encoder(VENDOR_INTEL, intel_only), "obs_qsv11_v2");
  expect("No hardware encoder falls back to x264", choose_video_encoder(VENDOR_INTEL, no_hardware), "obs_x264");
  expect("x264 choice is marked software", {choose_video_encoder(VENDOR_INTEL, no_hardware).software ? "obs_x264" : nullptr}, "obs_x264");
  expect("Nothing registered gives no encoder", choose_video_encoder(VENDOR_AMD, {}), nullptr);
  expect("Forced x264 is honored", choose_video_encoder(VENDOR_AMD, amd_desktop, "obs_x264"), "obs_x264");
  expect("Forced unknown id is ignored", choose_video_encoder(VENDOR_AMD, amd_desktop, "bogus"), "h264_texture_amf");

  std::printf("%s\n", failures ? "SOME TESTS FAILED" : "ALL TESTS PASSED");
  return failures ? 1 : 0;
}
