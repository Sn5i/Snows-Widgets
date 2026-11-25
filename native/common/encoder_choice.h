// Choosing the H.264 encoder for the replay buffer.
//
// libobs renders on one graphics adapter (adapter 0, normally the GPU the display is attached to).
// "Texture" encoders read frames straight from that GPU, so they only work for its own vendor.
// Laptops are often Intel (adapter 0) + NVIDIA, and some PCs have no usable hardware encoder,
// so we fall back step by step instead of failing:
//
//   1. the adapter's own texture encoder (AMD AMF, NVIDIA NVENC, Intel QuickSync)
//   2. a hardware encoder that copies frames across GPUs (NVENC via CUDA, AMF fallback, QuickSync)
//   3. x264 on the CPU
//
// libobs only registers an encoder type when its hardware/driver is present, so "registered"
// is a good first signal. SNOW_VIDEO_ENCODER can force a specific encoder id (support/testing).
#pragma once

#include <set>
#include <string>

namespace snow {

constexpr unsigned VENDOR_AMD = 0x1002;
constexpr unsigned VENDOR_NVIDIA = 0x10DE;
constexpr unsigned VENDOR_INTEL = 0x8086;

struct EncoderChoice {
  const char* id = nullptr;  // libobs encoder type id, or nullptr when nothing usable exists
  const char* reason = "";   // short explanation, logged as [VIDEO_ENCODER_REASON]
  bool software = false;     // true for x264 (CPU)
};

inline EncoderChoice choose_video_encoder(unsigned adapter_vendor, const std::set<std::string>& registered,
                                          const std::string& forced = "") {
  auto has = [&](const char* id) { return registered.count(id) > 0; };

  if (!forced.empty()) {
    for (const char* id : {"h264_texture_amf", "obs_nvenc_h264_tex", "obs_qsv11_v2", "obs_nvenc_h264_cuda",
                           "h264_fallback_amf", "obs_qsv11", "obs_x264"}) {
      if (forced == id && has(id)) return {id, "forced by SNOW_VIDEO_ENCODER", forced == "obs_x264"};
    }
  }

  // 1. The rendering adapter's own encoder (zero-copy).
  if (adapter_vendor == VENDOR_AMD && has("h264_texture_amf")) return {"h264_texture_amf", "AMD AMF on the display GPU"};
  if (adapter_vendor == VENDOR_NVIDIA && has("obs_nvenc_h264_tex")) return {"obs_nvenc_h264_tex", "NVIDIA NVENC on the display GPU"};
  if (adapter_vendor == VENDOR_INTEL && has("obs_qsv11_v2")) return {"obs_qsv11_v2", "Intel QuickSync on the display GPU"};

  // 2. Hardware encoders that work while libobs renders on another GPU.
  if (has("obs_nvenc_h264_cuda")) return {"obs_nvenc_h264_cuda", "NVIDIA NVENC (CUDA copy from the display GPU)"};
  if (has("h264_fallback_amf")) return {"h264_fallback_amf", "AMD AMF (copy from the display GPU)"};
  if (has("obs_qsv11_v2")) return {"obs_qsv11_v2", "Intel QuickSync"};
  if (has("obs_qsv11")) return {"obs_qsv11", "Intel QuickSync (legacy)"};

  // 3. CPU.
  if (has("obs_x264")) return {"obs_x264", "no hardware H.264 encoder found; using x264 on the CPU", true};
  return {};
}

}  // namespace snow
