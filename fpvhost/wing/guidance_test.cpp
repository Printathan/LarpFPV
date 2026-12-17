// SPDX-License-Identifier: GPL-3.0-or-later
// Offline game trajectories. Run next to wing/chupito.dll with no devices.
#include <windows.h>
#include <algorithm>
#include <cmath>
#include <cstdio>
#include "chupito.h"

int main(int argc,char **) {
    auto lib=LoadLibraryW(L".\\wing\\chupito.dll");
    auto access=lib ? reinterpret_cast<GetChupitoApi>(GetProcAddress(lib,"chupito_access")) : nullptr;
    auto api=access ? access(kChupitoAbi) : nullptr;
    if (!api || !api->init("wing")) return 1;
    int fails=0;
    for(int c=0;c<6;++c) {
        ChupitoSample s{};
        ChupitoInput u{};
        u.radius = c==4 ? 40 : c==5 ? 80 : 55;
        const float h0=c==4?70:20;
        const bool home=c!=1 && c!=3;
        u.north=home ? (c==5?0:250) : 0;
        u.height=h0;
        u.mode=home?WingMode::Return:WingMode::Loiter;
        u.we=c>=2 ? 4.f:0;
        u.wn=c>=3 ? -2.f:0;
        if(!api->launch(c==4?1.57f:0,&s)) return 2;
        float nearest=1000,farthest=0,low=1000,high=-1000,slow=100,turn=0;
        for(int i=0;i<60000;++i){
            if(!api->step(&u,&s)) return 3;
            u.north+=s.vn*.002f; u.east+=s.ve*.002f;u.height-=s.vd*.002f;
            float d=std::hypot(u.north,u.east);
            if(argc>1 && i%2500==0) printf("%d %5.1f n%6.1f e%6.1f d%5.1f h%5.1f r%5.1f p%5.1f v%4.1f climb%5.1f power%4.2f\n",c,i*.002,u.north,u.east,d,u.height,s.roll*57.296,s.pitch*57.296,s.airspeed,-s.vd,s.power);
            if(!std::isfinite(d+u.height) || u.height<0 || std::abs(s.roll)>1.7f) { ++fails; break; }
            if (i>=30000) {
                nearest=std::min(nearest,d);farthest=std::max(farthest,d);
                low=std::min(low,u.height);high=std::max(high,u.height);slow=std::min(slow,s.airspeed);
                turn+=.002f*(u.north*s.ve-u.east*s.vn)/std::max(1.f,d*d);
            }
        }
        printf("case %d radius %.2f..%.2f height %.2f..%.2f slow %.2f turns %.2f\n",c,nearest,farthest,low,high,slow,turn/6.283f);
        float target=home?std::max(h0,float(u.returnHeight)):h0;
        if(!s.circling || nearest<u.radius-12 || farthest>u.radius+12 || low<target-5 || high>target+5 || slow<10 || turn<6.3f) ++fails;
        u.mode=WingMode::Manual;u.power=0;
        if(!api->step(&u,&s) || s.power!=0 || s.circling) return 4;
    }
    api->close();
    return fails?5:0;
}
