// Optional in-process video receiver for the Windows side of the translator.
// Never use Xbox pointers or guess which of the translator's queues owns a buffer.
#define NOMINMAX
#include <windows.h>
#include <dxgi1_6.h>
#include <d3d12.h>
#include <wrl/client.h>
#include <cmath>
#include <atomic>
#include <new>
#include "analog.h"
#include "analog_shader.h"
using Microsoft::WRL::ComPtr;
namespace {
using Log = void (*)(const char*,...);
Log trace;
int mode;
SRWLOCK feedLock=SRWLOCK_INIT, renderLock=SRWLOCK_INIT;
AnalogFeed signalData{};
ULONGLONG updated;
std::atomic<unsigned> presents{0};
static_assert(sizeof(AnalogSignal)==2592);
std::atomic<ULONGLONG> lastDraw{0};
int publish(const AnalogFeed *v) {
    auto last=lastDraw.load();
    bool active=v && last && GetTickCount64()-last<250;
    // Simulation thread must never wait for presentation.
    if (!TryAcquireSRWLockExclusive(&feedLock)) return active;
    signalData = v ? *v : AnalogFeed{};
    updated = GetTickCount64();
    ReleaseSRWLockExclusive(&feedLock);
    return active;
}
bool readFeed(AnalogFeed &v) {
    if(!TryAcquireSRWLockShared(&feedLock)) return false;
    v=signalData;
    bool fresh=GetTickCount64()-updated<150;
    ReleaseSRWLockShared(&feedLock);
    return fresh && (v.height==480 || v.height==576);
}
constexpr unsigned N=4;
struct Frame {
    ComPtr<ID3D12Resource> upload;
    void *mapped=nullptr;
    ComPtr<ID3D12CommandAllocator> pool;
    ComPtr<ID3D12GraphicsCommandList> list;
    UINT64 completed=0;
};
struct Renderer {
    ComPtr<ID3D12Device> device;
    ComPtr<ID3D12CommandQueue> queue;
    ComPtr<ID3D12Fence> fence;
    ComPtr<ID3D12RootSignature> root;
    ComPtr<ID3D12DescriptorHeap> srv,rtv;
    ComPtr<ID3D12PipelineState> pipeline[3];
    ComPtr<ID3D12Resource> image[3];
    Frame frames[N];
    UINT64 submitted=0, skipped=0;
    UINT width=0,height=0,lines=0;
    DXGI_FORMAT format=DXGI_FORMAT_UNKNOWN;
    bool broken=false;
    D3D12_CPU_DESCRIPTOR_HANDLE target(UINT i) {
        auto h=rtv->GetCPUDescriptorHandleForHeapStart();
        h.ptr+=i*device->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV);
        return h;
    }
    bool ready() const {return !submitted || (fence && fence->GetCompletedValue()>=submitted);}
    bool check(HRESULT hr, int line) {
        if(SUCCEEDED(hr)) return true;
        trace("analog: GPU step %d failed 0x%08lx; bypass",line,(unsigned long)hr);
        broken=true; return false;
    }
#define CHECK(x) do {if(!check((x),__LINE__)) return false;} while(0)
    bool init(ID3D12CommandQueue *q, const D3D12_RESOURCE_DESC &d, UINT count) {
        width=(UINT)d.Width; height=d.Height; format=d.Format; lines=count;
        queue=q;
        CHECK(q->GetDevice(IID_PPV_ARGS(&device)));
        CHECK(device->CreateFence(0,D3D12_FENCE_FLAG_NONE,IID_PPV_ARGS(&fence)));
        D3D12_DESCRIPTOR_RANGE range{D3D12_DESCRIPTOR_RANGE_TYPE_SRV,1,0,0,0};
        D3D12_ROOT_PARAMETER args[3]{};
        args[0].ParameterType=D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
        args[0].DescriptorTable={1,&range};
        args[0].ShaderVisibility=D3D12_SHADER_VISIBILITY_PIXEL;
        args[1].ParameterType=D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;
        args[1].Constants={0,0,8};
        args[1].ShaderVisibility=D3D12_SHADER_VISIBILITY_PIXEL;
        D3D12_STATIC_SAMPLER_DESC sampler{};
        sampler.Filter=D3D12_FILTER_MIN_MAG_LINEAR_MIP_POINT;
        sampler.AddressU=sampler.AddressV=sampler.AddressW=D3D12_TEXTURE_ADDRESS_MODE_CLAMP;
        sampler.ComparisonFunc=D3D12_COMPARISON_FUNC_ALWAYS;
        sampler.MaxAnisotropy=1;
        sampler.ShaderVisibility=D3D12_SHADER_VISIBILITY_PIXEL;
        args[2].ParameterType=D3D12_ROOT_PARAMETER_TYPE_CBV;
        args[2].Descriptor={1,0};
        args[2].ShaderVisibility=D3D12_SHADER_VISIBILITY_PIXEL;
        D3D12_ROOT_SIGNATURE_DESC desc{3,args,1,&sampler,D3D12_ROOT_SIGNATURE_FLAG_NONE};
        ComPtr<ID3DBlob> blob;
        // Use the runtime already loaded by Vodka. Do not select an SDK at mod load.
        auto proc=GetProcAddress(GetModuleHandleW(L"d3d12.dll"),"D3D12SerializeRootSignature");
        decltype(&D3D12SerializeRootSignature) serialize=nullptr;
        memcpy(&serialize,&proc,sizeof(proc));
        if(!serialize) {trace("analog: no D3D12 serializer"); return false;}
        CHECK(serialize(&desc,D3D_ROOT_SIGNATURE_VERSION_1,&blob,nullptr));
        CHECK(device->CreateRootSignature(0,blob->GetBufferPointer(),blob->GetBufferSize(),IID_PPV_ARGS(&root)));
        D3D12_DESCRIPTOR_HEAP_DESC heap{D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,3,D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,0};
        CHECK(device->CreateDescriptorHeap(&heap,IID_PPV_ARGS(&srv)));
        heap={D3D12_DESCRIPTOR_HEAP_TYPE_RTV,2+N,D3D12_DESCRIPTOR_HEAP_FLAG_NONE,0};
        CHECK(device->CreateDescriptorHeap(&heap,IID_PPV_ARGS(&rtv)));
        const DXGI_FORMAT low=DXGI_FORMAT_R16G16B16A16_FLOAT;
        D3D12_HEAP_PROPERTIES props{};
        props.Type=D3D12_HEAP_TYPE_DEFAULT; props.CreationNodeMask=props.VisibleNodeMask=1;
        auto h=srv->GetCPUDescriptorHandleForHeapStart();
        D3D12_RESOURCE_DESC tex{};
        tex.Dimension=D3D12_RESOURCE_DIMENSION_TEXTURE2D;
        tex.DepthOrArraySize=tex.MipLevels=tex.SampleDesc.Count=1;
        for(UINT i=0;i<3;i++) {
            tex.Width=i?720:width; tex.Height=i?lines:height; tex.Format=i?low:format;
            tex.Flags=i?D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET:D3D12_RESOURCE_FLAG_NONE;
            CHECK(device->CreateCommittedResource(&props,D3D12_HEAP_FLAG_NONE,&tex,
                  D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,nullptr,IID_PPV_ARGS(&image[i])));
            device->CreateShaderResourceView(image[i].Get(),nullptr,h);
            h.ptr+=device->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            if(i) device->CreateRenderTargetView(image[i].Get(),nullptr,target(i-1));
        }
        D3D12_GRAPHICS_PIPELINE_STATE_DESC p{};
        p.pRootSignature=root.Get();
        p.VS={fx_vertex,sizeof(fx_vertex)};
        p.SampleMask=UINT_MAX; p.SampleDesc.Count=1; p.NumRenderTargets=1;
        p.RasterizerState.FillMode=D3D12_FILL_MODE_SOLID;
        p.RasterizerState.CullMode=D3D12_CULL_MODE_NONE;
        p.RasterizerState.DepthClipEnable=TRUE;
        p.PrimitiveTopologyType=D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
        auto &blend=p.BlendState.RenderTarget[0];
        blend.SrcBlend=blend.SrcBlendAlpha=D3D12_BLEND_ONE;
        blend.DestBlend=blend.DestBlendAlpha=D3D12_BLEND_ZERO;
        blend.BlendOp=blend.BlendOpAlpha=D3D12_BLEND_OP_ADD;
        blend.LogicOp=D3D12_LOGIC_OP_NOOP;
        blend.RenderTargetWriteMask=D3D12_COLOR_WRITE_ENABLE_ALL;
        const D3D12_SHADER_BYTECODE shaders[]={{fx_sensor,sizeof(fx_sensor)},{fx_receiver,sizeof(fx_receiver)},{fx_display,sizeof(fx_display)}};
        for(UINT i=0;i<3;i++) {
            p.PS=shaders[i]; p.RTVFormats[0]=i==2?format:low;
            CHECK(device->CreateGraphicsPipelineState(&p,IID_PPV_ARGS(&pipeline[i])));
        }
        D3D12_HEAP_PROPERTIES up{};
        up.Type=D3D12_HEAP_TYPE_UPLOAD;
        up.CreationNodeMask=up.VisibleNodeMask=1;
        D3D12_RESOURCE_DESC buf{};
        buf.Dimension=D3D12_RESOURCE_DIMENSION_BUFFER;
        buf.Width=(sizeof(AnalogSignal)+255)&~255ull;
        buf.Height=buf.DepthOrArraySize=buf.MipLevels=buf.SampleDesc.Count=1;
        buf.Layout=D3D12_TEXTURE_LAYOUT_ROW_MAJOR;
        for(auto &f:frames) {
            CHECK(device->CreateCommittedResource(&up,D3D12_HEAP_FLAG_NONE,&buf,
                  D3D12_RESOURCE_STATE_GENERIC_READ,nullptr,IID_PPV_ARGS(&f.upload)));
            D3D12_RANGE noRead{};
            CHECK(f.upload->Map(0,&noRead,&f.mapped));
            CHECK(device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT,IID_PPV_ARGS(&f.pool)));
            CHECK(device->CreateCommandList(0,D3D12_COMMAND_LIST_TYPE_DIRECT,f.pool.Get(),nullptr,IID_PPV_ARGS(&f.list)));
            CHECK(f.list->Close());
        }
        trace("analog: receiver ready %ux%u format=%u -> 720x%u",width,height,(unsigned)format,lines);
        return true;
    }
    bool draw(ID3D12Resource *back, const AnalogFeed &v) {
        const UINT idx=submitted%N;
        Frame &f=frames[idx];
        const UINT64 done=fence->GetCompletedValue();
        if(done==UINT64_MAX) {broken=true; return false;}
        if(done<f.completed) {++skipped; return true;}
        CHECK(f.pool->Reset());
        auto *cmd=f.list.Get();
        CHECK(cmd->Reset(f.pool.Get(),nullptr));
        auto barrier=[&](ID3D12Resource *res,D3D12_RESOURCE_STATES before,D3D12_RESOURCE_STATES after) {
            D3D12_RESOURCE_BARRIER b{};
            b.Type=D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;
            b.Transition={res,D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,before,after};
            cmd->ResourceBarrier(1,&b);
        };
        constexpr auto read=D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
        constexpr auto write=D3D12_RESOURCE_STATE_RENDER_TARGET;
        constexpr auto present=D3D12_RESOURCE_STATE_PRESENT;
        barrier(back,present,D3D12_RESOURCE_STATE_COPY_SOURCE);
        barrier(image[0].Get(),read,D3D12_RESOURCE_STATE_COPY_DEST);
        cmd->CopyResource(image[0].Get(),back);
        barrier(image[0].Get(),D3D12_RESOURCE_STATE_COPY_DEST,read);
        barrier(back,D3D12_RESOURCE_STATE_COPY_SOURCE,write);
        device->CreateRenderTargetView(back,nullptr,target(2+idx));
        ID3D12DescriptorHeap *heaps[]={srv.Get()};
        cmd->SetDescriptorHeaps(1,heaps);
        cmd->SetGraphicsRootSignature(root.Get());
        cmd->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        float active=v.wide?1.f:fminf(1.f,4.f*height/(3.f*width));
        const float params[]={active,float(lines),v.luma,v.chroma,v.sharp,
            float(v.field%4096),1.f,format==DXGI_FORMAT_R10G10B10A2_UNORM?1.f:0.f};
        // This slot's fence has passed, so the GPU is done reading its previous field.
        memcpy(f.mapped,&v.link,sizeof(v.link));
        cmd->SetGraphicsRootConstantBufferView(2,f.upload->GetGPUVirtualAddress());
        cmd->SetGraphicsRoot32BitConstants(1,8,params,0);
        auto sh=srv->GetGPUDescriptorHandleForHeapStart();
        for(UINT i=0;i<3;i++) {
            if(i<2) barrier(image[i+1].Get(),read,write);
            auto rt=target(i==2?2+idx:i);
            cmd->OMSetRenderTargets(1,&rt,FALSE,nullptr);
            LONG w=i==2?LONG(width):720, h=i==2?LONG(height):LONG(lines);
            const D3D12_VIEWPORT vp{0,0,float(w),float(h),0,1};
            const D3D12_RECT clip{0,0,w,h};
            cmd->RSSetViewports(1,&vp); cmd->RSSetScissorRects(1,&clip);
            cmd->SetPipelineState(pipeline[i].Get());
            cmd->SetGraphicsRootDescriptorTable(0,sh);
            cmd->DrawInstanced(3,1,0,0);
            if(i<2) barrier(image[i+1].Get(),write,read);
            sh.ptr+=device->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
        }
        barrier(back,write,present);
        CHECK(cmd->Close());
        ID3D12CommandList *lists[]={cmd};
        queue->ExecuteCommandLists(1,lists);
        f.completed=++submitted;
        CHECK(queue->Signal(fence.Get(),submitted));
        lastDraw.store(GetTickCount64());
        if(submitted==1 || submitted%600==0)
            trace("analog: submitted=%llu busy=%llu luma=%.1f chroma=%.1f active=%.3f",submitted,skipped,v.luma,v.chroma,active);
        return true;
    }
#undef CHECK
};

// No retained swap-chain buffers. The compositor can resize or replace the chain.
// A new target waits for old private textures to retire by bypassing, never blocking.
Renderer *renderer;
void process(ID3D12CommandQueue *q, ID3D12Resource *back, const AnalogFeed &v) {
    auto d=back->GetDesc();
    if (d.Dimension!=D3D12_RESOURCE_DIMENSION_TEXTURE2D || d.SampleDesc.Count!=1 ||
        d.DepthOrArraySize!=1 || d.MipLevels!=1 || !(d.Flags&D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET) ||
        (d.Format!=DXGI_FORMAT_R8G8B8A8_UNORM && d.Format!=DXGI_FORMAT_B8G8R8A8_UNORM &&
         d.Format!=DXGI_FORMAT_R10G10B10A2_UNORM)) return;
    if(renderer && renderer->broken) return;
    if(renderer && (renderer->queue.Get()!=q || renderer->width!=d.Width || renderer->height!=d.Height ||
                     renderer->format!=d.Format || renderer->lines!=v.height)) {
        if(!renderer->ready()) return;
        delete renderer; renderer=nullptr;
    }
    if(!renderer) {
        renderer=new(std::nothrow) Renderer;
        if(!renderer) return;
        if(!renderer->init(q,d,v.height)) {renderer->broken=true;return;}
    }
    renderer->draw(back,v);
}

// The game loads the mod before creating its output window. Observe only
// the native DXGI dispatch table in this process, never the guest or a proxy.
// Chain-private queue association avoids guessing from ExecuteCommandLists.
const GUID queueKey={0x6936a37f,0xc44a,0x4331,{0xa9,0x84,0xee,0xb5,0xf3,0xd9,0x8c,0x65}};
using Make=HRESULT(STDMETHODCALLTYPE*)(IDXGIFactory2*,IUnknown*,HWND,const DXGI_SWAP_CHAIN_DESC1*,
        const DXGI_SWAP_CHAIN_FULLSCREEN_DESC*,IDXGIOutput*,IDXGISwapChain1**);
using Show=HRESULT(STDMETHODCALLTYPE*)(IDXGISwapChain*,UINT,UINT);
std::atomic<Make> makeOriginal{nullptr};
std::atomic<Show> showOriginal{nullptr};
SRWLOCK installLock=SRWLOCK_INIT;
template<class T> bool observe(void *obj,unsigned index,T replacement,std::atomic<T> &saved) {
    void **entry=(*static_cast<void***>(obj))+index;
    if (*entry==reinterpret_cast<void*>(replacement)) return true;
    if (saved.load()) return false;
    MEMORY_BASIC_INFORMATION mem{};
    if(!VirtualQuery(*entry,&mem,sizeof(mem)) || mem.AllocationBase!=GetModuleHandleW(L"dxgi.dll")) return false;
    DWORD prior=0;
    if(!VirtualProtect(entry,sizeof(void*),PAGE_READWRITE,&prior)) return false;
    void *original=*entry;
    saved.store(reinterpret_cast<T>(original));
    bool ok=InterlockedCompareExchangePointer(entry,reinterpret_cast<void*>(replacement),original)==original;
    DWORD unused;
    VirtualProtect(entry,sizeof(void*),prior,&unused);
    if(!ok) saved.store(nullptr);
    return ok;
}
void renderChain(IDXGISwapChain *chain) {
    ComPtr<ID3D12CommandQueue> q;
    UINT n=sizeof(ID3D12CommandQueue*);
    if(FAILED(chain->GetPrivateData(queueKey,&n,q.GetAddressOf())) || !q) return;
    const unsigned count=++presents;
    if(count==1) trace("analog: native Present observed, mode=%d",mode);
    if(mode!=2) return;
    AnalogFeed v{};
    if(!readFeed(v)) return;
    ComPtr<IDXGISwapChain3> sc;
    if(FAILED(chain->QueryInterface(IID_PPV_ARGS(&sc)))) return;
    ComPtr<ID3D12Resource> buffer;
    if(FAILED(sc->GetBuffer(sc->GetCurrentBackBufferIndex(),IID_PPV_ARGS(&buffer)))) return;
    process(q.Get(),buffer.Get(),v);
}
HRESULT STDMETHODCALLTYPE show(IDXGISwapChain *chain,UINT interval,UINT flags) {
    if(!(flags&(DXGI_PRESENT_TEST|DXGI_PRESENT_DO_NOT_WAIT)) && TryAcquireSRWLockExclusive(&renderLock)) {
        renderChain(chain);
        ReleaseSRWLockExclusive(&renderLock);
    }
    return showOriginal.load()(chain,interval,flags);
}
HRESULT STDMETHODCALLTYPE make(IDXGIFactory2 *factory,IUnknown *device,HWND hwnd,
     const DXGI_SWAP_CHAIN_DESC1 *desc,const DXGI_SWAP_CHAIN_FULLSCREEN_DESC *full,
     IDXGIOutput *out,IDXGISwapChain1 **result) {
    HRESULT hr=makeOriginal.load()(factory,device,hwnd,desc,full,out,result);
    if(FAILED(hr) || !result || !*result || !desc || !device) return hr;
    DWORD pid=0;
    GetWindowThreadProcessId(hwnd,&pid);
    if(pid!=GetCurrentProcessId()) return hr;
    ComPtr<ID3D12CommandQueue> q;
    if(FAILED(device->QueryInterface(IID_PPV_ARGS(&q))) || q->GetDesc().Type!=D3D12_COMMAND_LIST_TYPE_DIRECT) return hr;
    char cls[128]={};
    GetClassNameA(hwnd,cls,sizeof(cls));
    trace("analog: DXGI window %s %ux%u format=%u buffers=%u",cls,desc->Width,desc->Height,(unsigned)desc->Format,desc->BufferCount);
    if(lstrcmpiA(cls,"sgaWindowClass") && lstrcmpiA(cls,"LarpFPV-Test")) return hr;
    ComPtr<IDXGISwapChain3> chain;
    if(FAILED((*result)->QueryInterface(IID_PPV_ARGS(&chain)))) return hr;
    AcquireSRWLockExclusive(&installLock);
    // IDXGISwapChain::Present (8), IDXGIFactory2::CreateSwapChainForHwnd (15).
    bool ok=observe(chain.Get(),8,&show,showOriginal);
    ReleaseSRWLockExclusive(&installLock);
    if(!ok || FAILED(chain->SetPrivateDataInterface(queueKey,q.Get())))
        trace("analog: unsupported presentation interface, bypass");
    else trace("analog: native output registered");
    return hr;
}
} // namespace
extern "C" __declspec(dllexport) AnalogPublish analog_start_v2(Log log,int requested) {
    if(!log || requested<1 || requested>2 || makeOriginal.load()) return nullptr;
    trace=log; mode=requested;
    ComPtr<IDXGIFactory2> factory;
    if(FAILED(CreateDXGIFactory2(0,IID_PPV_ARGS(&factory))) || !observe(factory.Get(),15,&make,makeOriginal)) {
        trace("analog: native factory unavailable, bypass");
        return nullptr;
    }
    trace("analog: watching for translator output, mode=%d receiver=" ANALOG_VERSION "",mode);
    return publish;
}
