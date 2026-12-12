// Offline diagnostic. Build as an EXE only, never linked to the mod.
// Uses a hidden local test window and a real DXGI flip chain.
#include "analog.cpp"
#include <cstdio>
#include <cstdarg>
#include <cstdlib>
#include <initializer_list>
void report(const char *fmt,...) {
    va_list v; va_start(v,fmt); vprintf(fmt,v); va_end(v); puts(""); fflush(stdout);
}
#define HR(expr) do { HRESULT hr_=(expr); if(FAILED(hr_)){report("FAIL line %d: %08lx",__LINE__,(unsigned long)hr_);return 1;} }while(0)
#define TEST(expr) do { if(!(expr)){report("FAIL line %d: %s",__LINE__,#expr);return 1;} }while(0)
int main(int argc,char**) {
    auto publishFrame=analog_start_v2(report,2);
    TEST(publishFrame);
    ComPtr<IDXGIFactory4> fac; HR(CreateDXGIFactory2(0,IID_PPV_ARGS(&fac)));
    ComPtr<IDXGIAdapter> adapter;
    if(argc==1) HR(fac->EnumWarpAdapter(IID_PPV_ARGS(&adapter)));
    ComPtr<ID3D12Device> dev;
    HR(D3D12CreateDevice(adapter.Get(),D3D_FEATURE_LEVEL_11_0,IID_PPV_ARGS(&dev)));
    D3D12_COMMAND_QUEUE_DESC qd{};
    ComPtr<ID3D12CommandQueue> q;
    HR(dev->CreateCommandQueue(&qd,IID_PPV_ARGS(&q)));
    WNDCLASSW wc{};
    wc.lpfnWndProc=DefWindowProcW; wc.hInstance=GetModuleHandleW(nullptr);
    wc.lpszClassName=L"LarpFPV-Test";
    TEST(RegisterClassW(&wc));
    HWND wnd=CreateWindowW(wc.lpszClassName,L"Analog test",WS_OVERLAPPEDWINDOW,0,0,320,200,nullptr,nullptr,wc.hInstance,nullptr);
    TEST(wnd);
    ComPtr<ID3D12Fence> sync; HR(dev->CreateFence(0,D3D12_FENCE_FLAG_NONE,IID_PPV_ARGS(&sync)));
    UINT64 value=0;
    ComPtr<ID3D12CommandAllocator> alloc;
    ComPtr<ID3D12GraphicsCommandList> list;
    HR(dev->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT,IID_PPV_ARGS(&alloc)));
    HR(dev->CreateCommandList(0,D3D12_COMMAND_LIST_TYPE_DIRECT,alloc.Get(),nullptr,IID_PPV_ARGS(&list)));
    HR(list->Close());
    auto submit=[&]() -> bool {
        if(FAILED(list->Close())) return false;
        ID3D12CommandList *ls[]={list.Get()};
        q->ExecuteCommandLists(1,ls);
        if(FAILED(q->Signal(sync.Get(),++value)))return false;
        for(int i=0;i<5000 && sync->GetCompletedValue()<value;i++)Sleep(1);
        return sync->GetCompletedValue()==value;
    };
    auto barrier=[&](ID3D12Resource *buf,D3D12_RESOURCE_STATES a,D3D12_RESOURCE_STATES b) {
        D3D12_RESOURCE_BARRIER r{}; r.Transition={buf,0,a,b};list->ResourceBarrier(1,&r);
    };
    DXGI_SWAP_CHAIN_DESC1 desc{};
    desc.BufferCount=3;desc.Width=1280;desc.Height=720;
    desc.SampleDesc.Count=1;desc.BufferUsage=DXGI_USAGE_RENDER_TARGET_OUTPUT;
    desc.Format=DXGI_FORMAT_R8G8B8A8_UNORM;desc.SwapEffect=DXGI_SWAP_EFFECT_FLIP_DISCARD;
    ComPtr<IDXGISwapChain1> raw;
    HR(fac->CreateSwapChainForHwnd(q.Get(),wnd,&desc,nullptr,nullptr,&raw));
    ComPtr<IDXGISwapChain3> sc;HR(raw.As(&sc));
    HR(sc->Present(0,0));
    TEST(presents==1 && !renderer);
    for(int test=0;test<3;test++) {
        if(test==1) {desc.Width=1920;desc.Height=1080;desc.Format=DXGI_FORMAT_R10G10B10A2_UNORM;}
        if(test==2) {desc.Width=3840;desc.Height=2160;}
        if(test) HR(sc->ResizeBuffers(3,desc.Width,desc.Height,desc.Format,0));
        ComPtr<ID3D12Resource> back;HR(sc->GetBuffer(sc->GetCurrentBackBufferIndex(),IID_PPV_ARGS(&back)));
        D3D12_DESCRIPTOR_HEAP_DESC hd{D3D12_DESCRIPTOR_HEAP_TYPE_RTV,1,D3D12_DESCRIPTOR_HEAP_FLAG_NONE,0};
        ComPtr<ID3D12DescriptorHeap> rt; HR(dev->CreateDescriptorHeap(&hd,IID_PPV_ARGS(&rt)));
        // Repaint the same source for clean, displaced, lost and recovered fields.
        float baseline=0;
        float previous[400]{};
        for(unsigned stage=0;stage<9;stage++) {
            auto h=rt->GetCPUDescriptorHandleForHeapStart();
            dev->CreateRenderTargetView(back.Get(),nullptr,h);
            HR(alloc->Reset());HR(list->Reset(alloc.Get(),nullptr));
            barrier(back.Get(),D3D12_RESOURCE_STATE_PRESENT,D3D12_RESOURCE_STATE_RENDER_TARGET);
            float gray[]={.2f,.2f,.2f,1},white[]={.8f,.8f,.8f,1};
            list->ClearRenderTargetView(h,gray,0,nullptr);
            D3D12_RECT right{LONG(desc.Width/2),0,LONG(desc.Width),LONG(desc.Height)};
            list->ClearRenderTargetView(h,white,1,&right);
            // Equal luma, opposite color. Red should spread several pixels farther
            // than the sharp luminance transition above.
            float redSide[]={.85f,.25f,.25f,1}, greenSide[]={.25f,.55562f,.25f,1};
            D3D12_RECT aLeft{0,170,LONG(desc.Width/2),240},aRight{LONG(desc.Width/2),170,LONG(desc.Width),240};
            list->ClearRenderTargetView(h,redSide,1,&aLeft);
            list->ClearRenderTargetView(h,greenSide,1,&aRight);
            barrier(back.Get(),D3D12_RESOURCE_STATE_RENDER_TARGET,D3D12_RESOURCE_STATE_PRESENT);
            TEST(submit());
            AnalogFeed a{test==1?576u:480u,15,test==1?0u:1u,205,52,.55f,{}};
            if(stage>=7) {
                a.link.loss=.179f; // observed at 177 m
                a.field=1000+stage;
            } else if(stage>=4) {
                // No per-line data from the shared profile. F4 still drives breakup.
                a.link.loss=stage==4 ? .47f : stage==5 ? 1.f : 0.f;
            } else if(stage) {
                a.link.count=test==1 ? 313 : 263;
                for(unsigned i=0;i<a.link.count;i++) {
                    auto row=a.link.lines+8*i;
                    row[2]=row[3]=stage==2 ? 0 : 255;
                    row[4]=stage==1 ? 192 : 128; // 1/8 width to the right
                    row[6]=row[7]=128;
                }
                if(stage==2) a.link.roll=.35f;
            }
            publishFrame(&a);
            renderChain(sc.Get());
            TEST(renderer && !renderer->broken && renderer->submitted==stage+1);
            D3D12_RESOURCE_DESC bd{};bd.Dimension=D3D12_RESOURCE_DIMENSION_BUFFER;
            bd.Width=desc.Width*4*2;bd.Height=bd.DepthOrArraySize=bd.MipLevels=bd.SampleDesc.Count=1;
            bd.Layout=D3D12_TEXTURE_LAYOUT_ROW_MAJOR;
            D3D12_HEAP_PROPERTIES props{};props.Type=D3D12_HEAP_TYPE_READBACK;
            ComPtr<ID3D12Resource> dst;
            HR(dev->CreateCommittedResource(&props,D3D12_HEAP_FLAG_NONE,&bd,D3D12_RESOURCE_STATE_COPY_DEST,nullptr,IID_PPV_ARGS(&dst)));
            HR(alloc->Reset());HR(list->Reset(alloc.Get(),nullptr));
            barrier(back.Get(),D3D12_RESOURCE_STATE_PRESENT,D3D12_RESOURCE_STATE_COPY_SOURCE);
            D3D12_TEXTURE_COPY_LOCATION from{},to{};
            from.pResource=back.Get();from.Type=D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
            to.pResource=dst.Get();to.Type=D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
            to.PlacedFootprint.Footprint={desc.Format,desc.Width,1,1,desc.Width*4};
            D3D12_BOX box{0,100,0,desc.Width,101,1};
            list->CopyTextureRegion(&to,0,0,0,&from,&box);
            box.top=200; box.bottom=201;
            to.PlacedFootprint.Offset=desc.Width*4;
            list->CopyTextureRegion(&to,0,0,0,&from,&box);
            barrier(back.Get(),D3D12_RESOURCE_STATE_COPY_SOURCE,D3D12_RESOURCE_STATE_PRESENT);
            TEST(submit());
            void *bytes=nullptr;HR(dst->Map(0,nullptr,&bytes));
            auto red=[&](unsigned i){ unsigned max=test?1023:255;return float(((UINT*)bytes)[i]&max)/max;};
            const UINT mid=desc.Width/2;
            report("bar=%.3f left=%.3f edge=%.3f/%.3f right=%.3f",red(0),red(mid-80),red(mid-1),red(mid),red(mid+80));
            TEST(test!=1 || red(0)==0);
            if(stage>=7) {
                // Check the flat gray region for clipped specks and for the
                // previous field tracking sideways (14 SD samples per field).
                float current[400]{};
                double mean=0,peak=0;
                for(int i=0;i<400;i++) {
                    current[i]=red(mid-460+i);
                    mean+=current[i]/400.;
                    peak=fmax(peak,fabs(current[i]-.2));
                }
                TEST(peak<.15);
                for(float &v:current) v-=float(mean);
                if(stage==8) {
                    int delta=int(round(14.*desc.Width*(test==1?.75:1.)/720.));
                    for(int offset:{-delta,0,delta}) {
                        double aa=0,bb=0,ab=0;
                        for(int i=80;i<320;i++) {
                            double u=current[i],v=previous[i+offset];
                            aa+=u*u;bb+=v*v;ab+=u*v;
                        }
                        report("near peak %.3f offset %d correlation %.3f",peak,offset,ab/sqrt(aa*bb));
                        TEST(aa>0 && bb>0 && fabs(ab)<.55*sqrt(aa*bb));
                    }
                }
                memcpy(previous,current,sizeof current);
            } else if(stage==1) {
                TEST(red(mid+80)<.26 && red(mid+desc.Width/5)>.74);
            } else if(stage==4) {
                double error=0;
                for(unsigned i=mid-400;i<mid-80;i++) error+=fabs(red(i)-.2)/320.;
                report("local partial loss error=%.3f",error);
                TEST(error>.008);
            } else if(stage==2 || stage==5) {
                double mean=0,sq=0;
                for(unsigned i=mid-400;i<mid+400;i++) {
                    mean+=red(i)/800.;
                    sq+=red(i)*red(i)/800.;
                }
                report("snow mean=%.3f deviation=%.3f",mean,sqrt(sq-mean*mean));
                TEST(sq-mean*mean>.006 && mean>.15 && mean<.6);
            } else {
                if(stage==0) baseline=red(mid);
                else TEST(fabs(red(mid)-baseline)<.005);
                TEST(fabs(red(mid-80)-.2)<.04 && fabs(red(mid+80)-.8)<.04);
                TEST(red(mid-1)>.26 && red(mid)<.74);
                TEST(test!=1 || red(0)==0);
                const unsigned colorMid=desc.Width+mid;
                report("color boundary %.3f %.3f %.3f %.3f",red(colorMid-80),red(colorMid-2),red(colorMid+2),red(colorMid+80));
                TEST(red(colorMid-80)>.78 && red(colorMid+80)<.32);
                TEST(red(colorMid+2)-red(colorMid+80)>.10);
                TEST(red(colorMid+2)-red(colorMid+80) > red(mid+80)-red(mid+2));
            }
            dst->Unmap(0,nullptr);
        }
        back.Reset();
        publishFrame(nullptr);HR(sc->Present(0,0));TEST(renderer->submitted==9);
        AnalogFeed a{test==1?576u:480u,15,test==1?0u:1u,205,52,.55f,{}};
        for(int i=0;i<8;i++) { publishFrame(&a); HR(sc->Present(0,0)); }
        TEST(!renderer->broken && renderer->submitted>9);
        for(int j=0;j<5000 && !renderer->ready();j++)Sleep(1);
        TEST(renderer->ready());
        publishFrame(nullptr);
    }
    report("PASS");
    return 0;
}
