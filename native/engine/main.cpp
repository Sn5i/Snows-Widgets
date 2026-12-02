// Snow Engine: Snow's Widgets' clipping engine (replay buffer, capture, audio tracks, encoding).
// Built on libobs from OBS Studio 33.0.1 (loaded at runtime; ABI checked against OBS 33 interfaces).
// Both snow-obs-widget.exe and snow-obs-mixer.exe are built from this file.
//
// Arguments: root output --scan
//        or: root output --serve|--serve-1440p fps seconds mixed separate display width height [tokens...]
// Tokens: audio devices ("in:{id}", "out:{id}") and options:
//   opt:size=WxH     output size (else 1920x1080, or 2560x1440 with --serve-1440p)
//   opt:kbps=N       video bitrate (else 20000, or 30000 with --serve-1440p)
//   opt:encoder=ID   video encoder id chosen by the app (falls back to the automatic H.264 choice)
//   opt:ext=mp4|mkv  file format
//   opt:muted=0,1,.. start muted, one value per audio device
// Commands on stdin: "save", "stop", "mute <device index> <0|1>", "volume <device index> <0-150 %>".
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <dxgi1_2.h>
#include "encoder_choice.h"
#pragma comment(lib, "dxgi.lib")
#include <psapi.h>
#include <cstdarg>
#include <cstdio>
#include <filesystem>
#include <iostream>
#include <string>
#include <set>
#include <vector>
#include <array>
#include <sstream>
#include <cmath>
#include <algorithm>
#include <memory>
#include <atomic>
#include <cstdint>
#include <stdexcept>
#include <chrono>
#include <fstream>
#include <cstdlib>
namespace fs=std::filesystem;
struct obs_module;
struct VideoInfo {
 const char* graphics_module; uint32_t fps_num,fps_den,base_width,base_height,output_width,output_height;
 int output_format; uint32_t adapter; bool gpu_conversion; int colorspace,range,scale_type;
};
struct AudioInfo { uint32_t samples_per_sec; int speakers; };
template<class T> T sym(HMODULE dll,const char* name) {
 auto p=GetProcAddress(dll,name); if(!p) throw std::runtime_error(std::string("Missing export: ")+name); return reinterpret_cast<T>(p);
}
struct Runtime { HMODULE dll=nullptr; void(*shutdown)()=nullptr; bool started=false; ~Runtime(){ if(started) shutdown(); if(dll) FreeLibrary(dll); } };
// Screen capture method for libobs monitor_capture: 2 = Windows Graphics Capture (default),
// 1 = DXGI Desktop Duplication, 0 = libobs auto. WGC is the default because Desktop Duplication
// fails on some NVIDIA setups (DuplicateOutput1 -> DXGI_ERROR_UNSUPPORTED) and then records black
// frames, and libobs' auto mode does not fall back. SNOW_CAPTURE_METHOD = wgc | dxgi | auto overrides.
static int capture_method(){
  char v[16]{}; DWORD n=GetEnvironmentVariableA("SNOW_CAPTURE_METHOD",v,sizeof(v));
  std::string m=n>0&&n<sizeof(v)?std::string(v,n):std::string();
  int method=m=="dxgi"?1:m=="auto"?0:2;
  std::cout<<"[CAPTURE_METHOD] "<<(method==1?"dxgi":method==2?"wgc":"auto")<<std::endl;
  return method;
}
int wmain(int argc,wchar_t** argv) {
 try {
  // GUI protocol: root, output, --scan OR --serve/--serve-1440p fps seconds mixed separate display width height [device tokens...]
  bool scan=argc==4 && std::wstring(argv[3])==L"--scan";
  bool qhd=argc>=11 && std::wstring(argv[3])==L"--serve-1440p";
  bool serve=qhd || (argc>=11 && std::wstring(argv[3])==L"--serve");
  if(!scan && !serve) throw std::runtime_error("Invalid GUI helper arguments");
  fs::path out=fs::absolute(argv[2]);
  auto utf8=[](const wchar_t* x){return fs::path(x).u8string();};
  fs::path root=fs::absolute(argv[1]), bin=root/L"bin"/L"64bit", plugins=root/L"obs-plugins"/L"64bit", data=root/L"data";
  if(!fs::is_regular_file(bin/L"obs.dll")) throw std::runtime_error("obs.dll not found");
  // Process-local search paths only, no modification of Windows or OBS settings.
  if(!SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS)) throw std::runtime_error("SetDefaultDllDirectories failed");
  if(!AddDllDirectory(bin.c_str()) || !AddDllDirectory(plugins.c_str())) throw std::runtime_error("AddDllDirectory failed");
  fs::current_path(bin);
  struct Meter { std::string name; std::atomic<float> peak{-96}; void* handle=nullptr; };
  std::vector<std::unique_ptr<Meter>> meters;
  Runtime r;
  r.dll=LoadLibraryExW((bin/L"obs.dll").c_str(),nullptr,LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR|LOAD_LIBRARY_SEARCH_DEFAULT_DIRS);
  if(!r.dll) throw std::runtime_error("LoadLibraryEx failed: "+std::to_string(GetLastError()));
  using LogCB=void(*)(int,const char*,va_list,void*);
  auto setlog=sym<void(*)(LogCB,void*)>(r.dll,"base_set_log_handler");
  setlog(+[](int lvl,const char* fmt,va_list args,void*){std::fprintf(stderr,"[%d] ",lvl);std::vfprintf(stderr,fmt,args);std::fprintf(stderr,"\n");std::fflush(stderr);},nullptr);
  auto version=sym<const char*(*)()>(r.dll,"obs_get_version_string");
  std::string v=version(); std::cout<<"[VERSION] "<<v<<std::endl;
  if(v!="33.0.1") throw std::runtime_error("This diagnostic is ABI-pinned to OBS 33.0.1");
  auto startup=sym<bool(*)(const char*,const char*,void*)>(r.dll,"obs_startup");
  r.shutdown=sym<void(*)()>(r.dll,"obs_shutdown");
  auto configDir=fs::temp_directory_path()/L"SnowWidgets-obs-config"; fs::create_directories(configDir); auto config=configDir.u8string();
  if(!startup("en-US",config.c_str(),nullptr)) throw std::runtime_error("obs_startup failed"); r.started=true;
  auto add_data=sym<void(*)(const char*)>(r.dll,"obs_add_data_path");
  auto coredata=(data/L"libobs").u8string(); add_data(coredata.c_str());
  auto video=sym<int(*)(VideoInfo*)>(r.dll,"obs_reset_video");
  auto audio=sym<bool(*)(const AudioInfo*)>(r.dll,"obs_reset_audio");
  auto graphics=(bin/L"libobs-d3d11.dll").u8string();
  // NV12=2, Rec.709=2, partial range=1. Keep the established libobs scaling filter.
  std::string opt_size, opt_kbps, opt_encoder, opt_ext="mp4", opt_muted;
  if(serve) for(int i=11;i<argc;i++){
    auto token=utf8(argv[i]); if(token.rfind("opt:",0)!=0) continue;
    auto eq=token.find('='); if(eq==std::string::npos) continue;
    auto key=token.substr(4,eq-4), value=token.substr(eq+1);
    if(key=="size") opt_size=value; else if(key=="kbps") opt_kbps=value; else if(key=="encoder") opt_encoder=value;
    else if(key=="ext" && (value=="mp4"||value=="mkv")) opt_ext=value; else if(key=="muted") opt_muted=value;
  }
  unsigned fps=scan?30:std::stoul(argv[4]),duration=scan?30:std::stoul(argv[5]);
  bool mixed=scan || std::wstring(argv[6])==L"1", separate=scan || std::wstring(argv[7])==L"1";
  if(!separate) mixed=true;
  if(!std::set<unsigned>{15,30,60,120}.count(fps)||!std::set<unsigned>{30,60,120,180,240,300,420,480,540}.count(duration)) throw std::runtime_error("Invalid FPS or duration");
  unsigned w=scan?1920:std::stoul(argv[9]),h=scan?1080:std::stoul(argv[10]);
  if(!w || !h) throw std::runtime_error("Invalid monitor dimensions");
  // Fit non-16:9 monitors into a 16:9 canvas via a scene below.
  unsigned out_width=qhd?2560:1920, out_height=qhd?1440:1080;
  int bitrate=qhd?30000:20000;
  if(!opt_size.empty()){auto x=opt_size.find('x'); if(x!=std::string::npos){unsigned ow=std::stoul(opt_size.substr(0,x)),oh=std::stoul(opt_size.substr(x+1)); if(ow>=320 && oh>=240 && ow<=7680 && oh<=4320){out_width=ow&~1u;out_height=oh&~1u;}}}
  if(!opt_kbps.empty()){int k=std::stoi(opt_kbps); if(k>=1000 && k<=100000) bitrate=k;}
  bool wide=uint64_t(w)*9==uint64_t(h)*16;
  unsigned bw=wide?w:out_width,bh=wide?h:out_height;
  VideoInfo vi{graphics.c_str(),fps,1,bw,bh,out_width,out_height,2,0,true,2,1,2};
  std::cout<<"[VIDEO_PROFILE] "<<out_width<<"x"<<out_height<<" "<<fps<<" FPS "<<bitrate<<" kbps "<<opt_ext<<std::endl;
  int vr=video(&vi); std::cout<<"[VIDEO] reset="<<vr<<std::endl;
  if(vr!=0) throw std::runtime_error("Video initialization failed");
  AudioInfo ai{48000,2}; bool ar=audio(&ai); std::cout<<"[AUDIO] reset="<<ar<<std::endl;
  if(!ar) throw std::runtime_error("Audio initialization failed");
  auto open=sym<int(*)(obs_module**,const char*,const char*)>(r.dll,"obs_open_module");
  auto init=sym<bool(*)(obs_module*)>(r.dll,"obs_init_module");
  auto post=sym<void(*)()>(r.dll,"obs_post_load_modules");
  for(const char* name:{"win-capture","win-wasapi","obs-ffmpeg","obs-outputs","obs-x264","obs-nvenc","obs-qsv11"}) {
   auto module_dir=root/L"core"/name;
   auto p=module_dir/(std::string(name)+".dll"); auto d=module_dir/L"data";
   if(!fs::is_regular_file(p)){p=plugins/(std::string(name)+".dll");d=data/L"obs-plugins"/name;}
   std::cout<<"[PATH] "<<name<<" binary="<<p.u8string()<<" data="<<d.u8string()<<std::endl;
   if(fs::is_regular_file(p) && !AddDllDirectory(p.parent_path().c_str())) throw std::runtime_error("Cannot add module DLL directory: "+std::string(name));
   if(!fs::is_regular_file(p)){std::cout<<"[MODULE] "<<name<<" missing"<<std::endl;continue;}
   obs_module* m=nullptr; auto ps=p.generic_u8string(),ds=d.generic_u8string(); /* forward slashes: libobs derives the module name (and its cache folder) from the last "/" */ int n=open(&m,ps.c_str(),ds.c_str());
   bool ok=n==0 && m && init(m); std::cout<<"[MODULE] "<<name<<" open="<<n<<" initialized="<<ok<<std::endl;
  }
  post();
  auto enumerate=[&](const char* api,const char* label){std::set<std::string> ids; auto fn=sym<bool(*)(size_t,const char**)>(r.dll,api); const char* id=nullptr; for(size_t i=0;fn(i,&id);++i){if(id){ids.insert(id);std::cout<<"["<<label<<"] "<<id<<std::endl;}}return ids;};
  auto sources=enumerate("obs_enum_input_types","SOURCE"); auto encoders=enumerate("obs_enum_encoder_types","ENCODER"); auto outputs=enumerate("obs_enum_output_types","OUTPUT");
  bool ready=sources.count("monitor_capture") && sources.count("wasapi_input_capture") && sources.count("wasapi_output_capture") && outputs.count("replay_buffer");
  std::cout<<"[SUMMARY] capture_audio_replay_registered="<<ready<<" (inspect encoder list separately)"<<std::endl;
  if(!ready) throw std::runtime_error("Required capture components missing"); IDXGIFactory1* factory=nullptr;
  IDXGIAdapter1* adapter=nullptr;
  DXGI_ADAPTER_DESC1 desc{};
  HRESULT dx=CreateDXGIFactory1(__uuidof(IDXGIFactory1),reinterpret_cast<void**>(&factory));
  if(SUCCEEDED(dx) && factory) dx=factory->EnumAdapters1(0,&adapter);
  if(SUCCEEDED(dx) && adapter) dx=adapter->GetDesc1(&desc);
  if(adapter) adapter->Release();
  if(factory) factory->Release();
  // Adapter 0 is where libobs renders. If it cannot be read, still try the cross-GPU and CPU encoders.
  const unsigned adapter_vendor = SUCCEEDED(dx) ? desc.VendorId : 0;
  std::cout<<"[GPU_VENDOR] "<<adapter_vendor<<std::endl;
  char forced_buf[64]{};
  const DWORD forced_len = GetEnvironmentVariableA("SNOW_VIDEO_ENCODER", forced_buf, sizeof(forced_buf));
  const std::string forced = forced_len > 0 && forced_len < sizeof(forced_buf) ? std::string(forced_buf, forced_len) : std::string();
  snow::EncoderChoice encoder_choice = snow::choose_video_encoder(adapter_vendor, encoders, forced);
  // The app picks the encoder (brand + codec) from the scan; use it when this PC still has it.
  if(forced.empty() && !opt_encoder.empty()){
    if(encoders.count(opt_encoder)){ static std::string chosen_id; chosen_id=opt_encoder; encoder_choice={chosen_id.c_str(),"chosen in Snow's Widgets",opt_encoder=="obs_x264"}; }
    else std::cout<<"[VIDEO_ENCODER_FALLBACK] "<<opt_encoder<<" not available; using the automatic H.264 choice"<<std::endl;
  }
  const char* video_encoder_id = encoder_choice.id;
  if(!video_encoder_id) throw std::runtime_error("No H.264 encoder available (no hardware encoder and x264 is missing)");
  std::cout<<"[VIDEO_ENCODER] "<<video_encoder_id<<std::endl;
  std::cout<<"[VIDEO_ENCODER_REASON] "<<encoder_choice.reason<<std::endl;
  using P=void*;
#define API(name, type) auto name=sym<type>(r.dll,#name)
  API(obs_data_create,P(*)());
  API(obs_data_release,void(*)(P));
  API(obs_data_set_string,void(*)(P,const char*,const char*));
  API(obs_data_set_int,void(*)(P,const char*,long long));
  API(obs_data_set_bool,void(*)(P,const char*,bool));
  API(obs_source_create,P(*)(const char*,const char*,P,P));
  API(obs_source_release,void(*)(P));
  API(obs_get_source_properties,P(*)(const char*));
  API(obs_properties_get,P(*)(P,const char*));
  API(obs_properties_destroy,void(*)(P));
  API(obs_property_list_item_count,size_t(*)(P));
  API(obs_property_list_item_name,const char*(*)(P,size_t));
  API(obs_property_list_item_string,const char*(*)(P,size_t));
  API(obs_set_output_source,void(*)(uint32_t,P));
  API(obs_get_output_source,P(*)(uint32_t));
  API(obs_source_set_audio_mixers,void(*)(P,uint32_t));
  API(obs_video_encoder_create,P(*)(const char*,const char*,P,P));
  API(obs_audio_encoder_create,P(*)(const char*,const char*,P,size_t,P));
  API(obs_encoder_set_video,void(*)(P,P));
  API(obs_encoder_set_audio,void(*)(P,P));
  API(obs_get_video,P(*)());
  API(obs_get_audio,P(*)());
  API(obs_encoder_release,void(*)(P));
  API(obs_output_create,P(*)(const char*,const char*,P,P));
  API(obs_output_set_video_encoder,void(*)(P,P));
  API(obs_output_set_audio_encoder,void(*)(P,P,size_t));
  API(obs_output_start,bool(*)(P));
  API(obs_output_active,bool(*)(P));
  API(obs_output_stop,void(*)(P));
  API(obs_output_release,void(*)(P));
  API(obs_output_get_last_error,const char*(*)(P));
  API(obs_output_get_proc_handler,P(*)(P));
  API(proc_handler_call,bool(*)(P,const char*,P));
  API(obs_output_get_signal_handler,P(*)(P));
  API(signal_handler_connect,void(*)(P,const char*,void(*)(void*,P),void*));
  API(signal_handler_disconnect,void(*)(P,const char*,void(*)(void*,P),void*));
  auto require=[](P p,const char* label){if(!p) throw std::runtime_error(label);return p;};
  if(!scan) fs::create_directories(out);
  P display=nullptr, scene=nullptr;
  API(obs_scene_create,P(*)(const char*));
  API(obs_scene_get_source,P(*)(P));
  API(obs_scene_add,P(*)(P,P));
  API(obs_scene_release,void(*)(P));
  struct Vec2 {float x,y;};
  API(obs_sceneitem_set_scale,void(*)(P,const Vec2*));
  API(obs_sceneitem_set_pos,void(*)(P,const Vec2*));
  if(!scan){
    P ds=obs_data_create(); auto id=utf8(argv[8]);
    obs_data_set_string(ds,"monitor_id",id.c_str()); obs_data_set_int(ds,"method",capture_method()); obs_data_set_bool(ds,"capture_cursor",true);
    display=obs_source_create("monitor_capture","Snow display",ds,nullptr); obs_data_release(ds); require(display,"Monitor source failed");
    if(wide){obs_set_output_source(0,display); obs_source_release(display);} else {
    scene=require(obs_scene_create("Snow scene"),"Scene failed");
    P item=require(obs_scene_add(scene,display),"Scene item failed");
    float scale=(std::min)(float(out_width)/w,float(out_height)/h);
    Vec2 sc{scale,scale},pos{(out_width-w*scale)/2,(out_height-h*scale)/2};
    obs_sceneitem_set_scale(item,&sc); obs_sceneitem_set_pos(item,&pos);
    obs_set_output_source(0,obs_scene_get_source(scene)); obs_source_release(display); obs_scene_release(scene);
    }
  }
  API(obs_volmeter_create,P(*)(int));
  API(obs_volmeter_destroy,void(*)(P));
  API(obs_volmeter_attach_source,bool(*)(P,P));
  using MeterCB=void(*)(void*,const float*,const float*,const float*);
  API(obs_volmeter_add_callback,void(*)(P,MeterCB,void*));
  API(obs_volmeter_remove_callback,void(*)(P,MeterCB,void*));
  std::vector<std::pair<std::string,std::string>> chosen; std::vector<std::string> names;
  auto meter_cb=+[](void* ctx,const float*,const float* peak,const float*){float v=peak[0]; if(std::isfinite(peak[1])) v=(std::max)(v,peak[1]); static_cast<Meter*>(ctx)->peak.store(std::isfinite(v)?v:-96.f);};
  std::set<std::string> requested, found; std::vector<std::string> ordered_tokens, chosen_tokens;
  if(serve) for(int i=11;i<argc;i++){auto token=utf8(argv[i]);if(token.rfind("opt:",0)==0) continue;requested.insert(token);ordered_tokens.push_back(token);}
  for(unsigned group=0;group<2;group++) {
    const char* type=group==0?"wasapi_output_capture":"wasapi_input_capture";
    P props=require(obs_get_source_properties(type),"Audio properties unavailable"); P list=require(obs_properties_get(props,"device_id"),"Device list unavailable");
    size_t count=obs_property_list_item_count(list);
    for(size_t i=0;i<count;i++){
      const char* id=obs_property_list_item_string(list,i); const char* label=obs_property_list_item_name(list,i);
      if(!id || !label || std::string(id)=="default") continue;
      std::string token=std::string(group==0?"out:":"in:")+id;
      if(scan) std::cout<<"[SNOW_DEVICE] "<<token<<"\t"<<label<<std::endl;
      else if(requested.count(token)){chosen.emplace_back(type,id); names.emplace_back(label); chosen_tokens.push_back(token); found.insert(token);}
    }
    obs_properties_destroy(props);
  }
  if(scan) return 0;
  if(found!=requested) throw std::runtime_error("Selected audio device missing; rescan in settings");
  if(chosen.size()>6 || (separate && chosen.size()+(mixed && !chosen.empty()?1:0)>6)) throw std::runtime_error("Maximum six devices and six tracks including mix");
  // Mixer helper honors the explicit source order sent by the UI. No change to video pipeline.
  std::vector<std::pair<std::string,std::string>> sorted_chosen;std::vector<std::string> sorted_names;
  for(const auto& token:ordered_tokens){auto it=std::find(chosen_tokens.begin(),chosen_tokens.end(),token);if(it==chosen_tokens.end())throw std::runtime_error("Audio order mismatch");size_t idx=static_cast<size_t>(it-chosen_tokens.begin());sorted_chosen.push_back(chosen[idx]);sorted_names.push_back(names[idx]);}
  chosen.swap(sorted_chosen);names.swap(sorted_names);
  std::vector<unsigned> gains; char gain_env[128]{};DWORD gain_len=GetEnvironmentVariableA("SNOW_AUDIO_GAINS",gain_env,sizeof(gain_env));
  if(gain_len>=sizeof(gain_env))throw std::runtime_error("Audio mixer values too long");
  if(gain_len){std::istringstream input(gain_env);std::string field;while(std::getline(input,field,',')){size_t parsed=0;auto v=std::stoul(field,&parsed);if(parsed!=field.size()||v>150)throw std::runtime_error("Invalid audio gain");gains.push_back(static_cast<unsigned>(v));}}
  if(gains.empty())gains.resize(chosen.size(),100);if(gains.size()!=chosen.size())throw std::runtime_error("Audio gain count mismatch");
  API(obs_source_set_volume,void(*)(P,float));
  API(obs_source_set_muted,void(*)(P,bool));
  std::vector<bool> start_muted(chosen.size(),false);
  if(!opt_muted.empty()){std::istringstream mi(opt_muted);std::string f;size_t k=0;while(std::getline(mi,f,',') && k<start_muted.size()) start_muted[k++]=(f=="1");}
  if(chosen.empty()) mixed=false;
  size_t tracks=separate?chosen.size()+(mixed?1:0):(chosen.empty()?0:1); const bool silent_fallback=chosen.empty(); if(silent_fallback) tracks=1;
  for(size_t i=0;i<chosen.size();i++) {
    P settings=obs_data_create(); obs_data_set_string(settings,"device_id",chosen[i].second.c_str());
    P source=require(obs_source_create(chosen[i].first.c_str(),names[i].c_str(),settings,nullptr),"Audio source failed"); obs_data_release(settings);
    obs_source_set_volume(source,static_cast<float>(gains[i])/100.0f);obs_source_set_muted(source,gains[i]==0 || start_muted[i]);
    unsigned track=separate?static_cast<unsigned>(i)+(mixed?1:0):0; obs_source_set_audio_mixers(source,gains[i]==0?0u:((1u<<track)|(mixed?1u:0u)));
    std::cout<<"[MIXER] track="<<track+1<<" gain="<<gains[i]<<" muted="<<(gains[i]==0?1:0)<<" name="<<names[i]<<std::endl;
    auto meter=std::make_unique<Meter>(); meter->name=names[i]; meter->handle=require(obs_volmeter_create(0),"Meter failed"); meters.push_back(std::move(meter)); auto& m=meters.back(); obs_volmeter_add_callback(m->handle,meter_cb,m.get()); if(!obs_volmeter_attach_source(m->handle,source)) throw std::runtime_error("Meter attach failed");
    obs_set_output_source(static_cast<uint32_t>(i+1),source); obs_source_release(source); std::cout<<"[TRACK] "<<track+1<<" "<<names[i]<<std::endl;
  }
  
  if(mixed) std::cout<<"[TRACK] 1 Full mix"<<std::endl;
  P vs=obs_data_create(); obs_data_set_string(vs,"rate_control","CBR"); obs_data_set_int(vs,"bitrate",bitrate); obs_data_set_int(vs,"keyint_sec",2); if(encoder_choice.software){obs_data_set_string(vs,"preset","veryfast");obs_data_set_string(vs,"profile","high");} if(std::string(video_encoder_id).find("nvenc")!=std::string::npos){/* background replay: balanced preset, no multipass/lookahead (much lighter on the GPU, same look at this bitrate) */obs_data_set_string(vs,"preset","p4");obs_data_set_string(vs,"multipass","disabled");obs_data_set_bool(vs,"lookahead",false);}
  P ve=obs_video_encoder_create(video_encoder_id,"Snow video",vs,nullptr); obs_data_release(vs); require(ve,"Video encoder creation failed"); obs_encoder_set_video(ve,obs_get_video());
  std::vector<P> audio_encoders;
  for(size_t i=0;i<tracks;i++){P as=obs_data_create(); obs_data_set_int(as,"bitrate",192); auto name=silent_fallback?std::string("Silent Audio"):((mixed && i==0)?std::string("Full mix"):names[i-(mixed?1:0)]); P ae=require(obs_audio_encoder_create("ffmpeg_aac",name.c_str(),as,i,nullptr),"Audio encoder failed"); obs_data_release(as); obs_encoder_set_audio(ae,obs_get_audio()); audio_encoders.push_back(ae);}
  P os=obs_data_create(); auto dir=out.u8string(); obs_data_set_string(os,"directory",dir.c_str()); obs_data_set_string(os,"format","Snow-%CCYY-%MM-%DD-%hh-%mm-%ss"); obs_data_set_string(os,"extension",opt_ext.c_str()); obs_data_set_int(os,"max_time_sec",duration); obs_data_set_int(os,"max_size_mb",static_cast<long long>(duration)*(bitrate+1500)/6400+128); /* bitrate + audio, with headroom */ obs_data_set_bool(os,"allow_spaces",true);
  P output=obs_output_create("replay_buffer","Snow replay",os,nullptr); obs_data_release(os); require(output,"Replay output creation failed");
  obs_output_set_video_encoder(output,ve); for(size_t i=0;i<audio_encoders.size();i++){obs_output_set_audio_encoder(output,audio_encoders[i],i);obs_encoder_release(audio_encoders[i]);} obs_encoder_release(ve);
  std::atomic<bool> saved{false}; auto callback=+[](void* ctx,P){static_cast<std::atomic<bool>*>(ctx)->store(true);}; P signals=obs_output_get_signal_handler(output); signal_handler_connect(signals,"saved",callback,&saved);
  struct Calldata {uint8_t* stack=nullptr;size_t size=0,capacity=0;bool fixed=false;};
  API(bfree,void(*)(P));
  API(calldata_get_string,bool(*)(P,const char*,const char**));
  API(obs_get_total_frames,uint32_t(*)());
  API(obs_get_lagged_frames,uint32_t(*)());
  API(video_output_get_skipped_frames,uint32_t(*)(P));
  bool started=obs_output_start(output); bool success=started;
  if(started){
   std::cout<<"[SNOW_READY]"<<std::endl;
   auto begin=std::chrono::steady_clock::now(), last=begin, saveStart=begin;
   auto processTicks=[](){FILETIME creation{},exit{},kernel{},user{};if(!GetProcessTimes(GetCurrentProcess(),&creation,&exit,&kernel,&user)) return uint64_t(0);return ((uint64_t(kernel.dwHighDateTime)<<32)|kernel.dwLowDateTime)+((uint64_t(user.dwHighDateTime)<<32)|user.dwLowDateTime);};
   uint64_t lastTicks=processTicks(); SYSTEM_INFO si{};GetSystemInfo(&si);unsigned cpus=(std::max)(1u,static_cast<unsigned>(si.dwNumberOfProcessors));
   bool pending=false, stop=false; std::string commands; HANDLE input=GetStdHandle(STD_INPUT_HANDLE);
   while(!stop && obs_output_active(output)){
     DWORD bytes=0;
     if(!PeekNamedPipe(input,nullptr,0,nullptr,&bytes,nullptr)) break; // parent closed the pipe
     if(bytes){char buf[1024]; DWORD got=0; if(!ReadFile(input,buf,(std::min)(bytes,static_cast<DWORD>(sizeof(buf))),&got,nullptr)||!got) break; commands.append(buf,got);}
     size_t nl;
     while((nl=commands.find('\n'))!=std::string::npos){
       auto cmd=commands.substr(0,nl); commands.erase(0,nl+1); if(!cmd.empty() && cmd.back()=='\r') cmd.pop_back();
       if(cmd=="stop"){stop=true;break;}
       if(cmd.rfind("volume ",0)==0){
         std::istringstream vc(cmd.substr(7)); unsigned idx=0,pct=100;
         if(vc>>idx>>pct && idx<chosen.size() && pct<=150){P src=obs_get_output_source(idx+1); if(src){obs_source_set_volume(src,static_cast<float>(pct)/100.0f); obs_source_release(src); std::cout<<"[SNOW_VOLUME] "<<idx<<" "<<pct<<std::endl;}}
         continue;
       }
       if(cmd.rfind("mute ",0)==0){
         std::istringstream mc(cmd.substr(5)); unsigned idx=0,on=0;
         if(mc>>idx>>on && idx<chosen.size()){P src=obs_get_output_source(idx+1); if(src){obs_source_set_muted(src,on!=0); obs_source_release(src); std::cout<<"[SNOW_MUTED] "<<idx<<" "<<(on?1:0)<<std::endl;}}
         continue;
       }
       if(cmd=="save" && !pending){
         saved.store(false); Calldata cd{}; bool ok=proc_handler_call(obs_output_get_proc_handler(output),"save",&cd); if(cd.stack) bfree(cd.stack);
         if(ok){pending=true;saveStart=std::chrono::steady_clock::now();} else std::cout<<"[SNOW_SAVE_ERROR] Replay save request failed"<<std::endl;
       }
     }
     auto now=std::chrono::steady_clock::now();
     if(pending && saved.load()){
       Calldata cd{}; const char* path=nullptr;
       if(proc_handler_call(obs_output_get_proc_handler(output),"get_last_replay",&cd) && calldata_get_string(&cd,"path",&path) && path && *path && fs::is_regular_file(fs::u8path(path))) std::cout<<"[SNOW_SAVED] "<<path<<std::endl;
       else std::cout<<"[SNOW_SAVE_ERROR] Saved signal received but path unavailable"<<std::endl;
       if(cd.stack) bfree(cd.stack); pending=false;
     }
     if(pending && now-saveStart>std::chrono::seconds(60)){std::cout<<"[SNOW_SAVE_ERROR] Save timed out; restart clipping before retrying"<<std::endl; success=false;break;}
     if(now-last>=std::chrono::milliseconds(200)){
       auto ticks=processTicks();double delta=std::chrono::duration<double>(now-last).count(); double cpu=ticks>=lastTicks?100.0*(ticks-lastTicks)/10000000.0/delta/cpus:0;lastTicks=ticks;
       PROCESS_MEMORY_COUNTERS pm{};pm.cb=sizeof(pm);double ram=GetProcessMemoryInfo(GetCurrentProcess(),&pm,sizeof(pm))?pm.WorkingSetSize/1048576.0:0;
       std::cout<<"[SNOW_STATS] "<<std::chrono::duration_cast<std::chrono::seconds>(now-begin).count()<<" "<<obs_get_total_frames()<<" "<<obs_get_lagged_frames()<<" "<<video_output_get_skipped_frames(obs_get_video())<<" "<<cpu<<" "<<ram<<std::endl;
       for(size_t i=0;i<meters.size();i++) std::cout<<"[SNOW_METER] "<<i<<"\t"<<meters[i]->peak.load()<<"\t"<<meters[i]->name<<std::endl;
       last=now;
     }
     Sleep(50);
   }
  }
  if(started && !obs_output_active(output)){success=false;}
  if(!success){auto err=obs_output_get_last_error(output);std::cout<<"[ERROR] "<<(err?err:"Replay output failed")<<std::endl;}
  if(obs_output_active(output)){obs_output_stop(output); for(int i=0;i<100 && obs_output_active(output);i++) Sleep(100);}
  signal_handler_disconnect(signals,"saved",callback,&saved); obs_output_release(output);
  for(auto& m:meters){obs_volmeter_remove_callback(m->handle,meter_cb,m.get());obs_volmeter_destroy(m->handle);}
  for(uint32_t i=0;i<=chosen.size();i++) obs_set_output_source(i,nullptr);
  std::cout<<"[RESULT] engine_ok="<<success<<std::endl; return success?0:4;

 } catch(const std::exception& e){std::cout<<"[ERROR] "<<e.what()<<std::endl;return 2;}
}
