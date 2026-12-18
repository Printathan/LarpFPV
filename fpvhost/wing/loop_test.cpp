// SPDX-License-Identifier: GPL-3.0-or-later
// Run from the staging directory containing wing/chupito.dll and wing/chupito.xml.
#include <windows.h>
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>
#include "chupito.h"
int main(){
    auto m=LoadLibraryW(L".\\wing\\chupito.dll");
    auto fn=m ? reinterpret_cast<GetChupitoApi>(GetProcAddress(m,"chupito_access")) : nullptr;
    auto a=fn ? fn(kChupitoAbi) : nullptr;
    if(!a || fn(kChupitoAbi-1) || !a->init("wing")) return 1;
    std::vector<double> us;
    LARGE_INTEGER fq,t,u; QueryPerformanceFrequency(&fq);
    int failures=0;
    for(int kind=0;kind<6;++kind){
        ChupitoSample s{};
        if(!a->launch(0,&s) || s.elevons[0]!=0 || s.elevons[1]!=0) return 2;
        double h=1.55; float fastest=0, slowest=100;
        for(int i=0;i<5000;++i){
            float x=(kind==1 && i>=500 && i<630)?0.55f:0;
            float y=(kind==2 && i>=500 && i<630)?0.5f:0;
            float throttle=kind==3?1.f:kind==4?0:kind==5?.443f:.55f;
            QueryPerformanceCounter(&t);
            ChupitoInput input{x, y, throttle};
            const auto before=s;
            if(!a->step(&input,&s)) return 3;
            for(int j=0;j<2;++j) {
                // The output must follow actual servo travel (400 deg/s
                // over a 30-degree throw), even on an abrupt stick change.
                if(!std::isfinite(s.elevons[j]) || std::abs(s.elevons[j])>1.f ||
                   std::abs(s.elevons[j]-before.elevons[j])>.002f*400.f/30.f+1.e-6f)
                    return 5;
            }
            QueryPerformanceCounter(&u);
            us.push_back((u.QuadPart-t.QuadPart)*1.e6/fq.QuadPart);
            fastest=std::max(fastest,s.airspeed);slowest=std::min(slowest,s.airspeed);
            h-=s.vd*.002;
            if(i==629 || i==4999) printf("case %d @%.2fs R%6.1f P%6.1f Y%6.1f h%6.2f speed%5.1f (%4.1f..%4.1f) m/s power %.2f\n",kind,(i+1)*.002,s.roll*57.296,s.pitch*57.296,s.yaw*57.296,h,s.airspeed,slowest,fastest,s.power);
            if(i==629 && ((kind==1 && s.roll<.05f)||(kind==2 && s.pitch<.18f))) failures++;
            if(kind==3 && (std::abs(s.roll)>1.5f || std::abs(s.pitch)>1.5f)) failures++;
            if(!kind && (std::abs(s.roll)>0.35f || h<1.0 || s.airspeed<9)) failures++;
        }
    }
    std::sort(us.begin(),us.end());
    printf("controller + plant step p50 %.1f, p95 %.1f, p99 %.1f microseconds, failures %d\n",us[us.size()/2],us[us.size()*95/100],us[us.size()*99/100],failures);
    a->close();
    return failures?4:0;
}
