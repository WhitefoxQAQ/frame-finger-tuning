#include "finger-smoothing.hpp"
#include "live-meters.hpp"
#include <cassert>
#include <filesystem>
#include <iostream>
int main(){
    using namespace finger_smoothing;
    live_meter::Samples values{};
    values[64]=810;values[69]=910;values[72]=600;values[73]=700;
    assert(live_meter::indexPad(values,0,false)==600&&live_meter::indexPad(values,1,false)==700);
    assert(live_meter::indexPad(values,0,true)==810&&live_meter::indexPad(values,1,true)==910);
    assert(live_meter::padMaximum({590,595,600,600,600,600,605,610},300)==600);
    assert(!live_meter::padMaximum({590,600},300));
    assert(!live_meter::padMaximum({100,100,100,600,600,600,605,610},300));
    assert(!live_meter::padMaximum({600,600,600,600,600,600,600,600},450));
    assert(initial==75&&maximum==200&&limit(true)==100);
    assert(percent(left-100)==0&&percent(right+100)==200);
    for(int i=0;i<=200;i++)assert(percent(left+(right-left)*i/200.)==i);
    assert(hit(left,y)&&hit(right,y)&&!hit(left,y-44)&&!hit(right+21,y));
    char tmp[]="/tmp/fft-slider-XXXXXX";
    assert(mkdtemp(tmp));
    std::string path=std::string(tmp)+"/smoothing.txt";
    assert(load(path)==initial&&load(path,initialSpread)==50);
    assert(!hit(left,y,spreadY)&&!hit(right,spreadY)&&hit(spreadRight,spreadY,spreadY)&&!hit(804,spreadY,spreadY)&&!hit(998,spreadY,spreadY));
    for(int i=0;i<=100;i++)assert(percent(left+(spreadRight-left)*i/100.,true)==i);
    assert(nextMode(0)==2&&nextMode(2)==1&&nextMode(1)==0);
    assert(loadMode(path)==0);
    for(int i:{0,1,2,3})assert(save(path,i)&&loadMode(path)==(i==3?0:i));
    assert(setenv("XDG_RUNTIME_DIR",tmp,1)==0);
    {
        live_meter::Bus panel,driver;
        values[74]=300;values[75]=700;values[76]=250;values[77]=650;values[81]=198;
        driver.publish(values,live_meter::stamp());
        uint64_t when=0;live_meter::Samples received{};
        assert(panel.get(received,when)&&received==values);
        assert(live_meter::indexOutput(received,0,false)==300&&live_meter::indexOutput(received,0,true)==700);
        assert(live_meter::indexOutput(received,1,false)==250&&live_meter::indexOutput(received,1,true)==650);
        assert(driver.smoothing()==0&&driver.spreadDeadzone()==0);
        assert(driver.spreadMode()==0);
        for(unsigned i:{0u,2u,1u}){panel.setSpreadMode(i);assert(driver.spreadMode()==i+1);}
        panel.setSpreadDeadzone(true);
        assert(driver.spreadDeadzone()==2);
        panel.setSpreadDeadzone(false);
        assert(driver.spreadDeadzone()==1);
        for(int i=0;i<=100;i++){
            panel.setSmoothing(i);
            panel.setSpread(100-i);
            assert(driver.spread()==unsigned(101-i));
            assert(driver.smoothing()==unsigned(i+1));
            assert(save(path,i)&&load(path)==i);
        }
        assert(!save(path,-1)&&!save(path,101)&&load(path)==100);
        for(int i=101;i<=200;++i){
            panel.setSmoothing(i);
            assert(driver.smoothing()==unsigned(i+1));
            assert(save(path,i,maximum)&&load(path)==i);
            assert(load(path,initialSpread)==initialSpread);
        }
        panel.setSmoothing(201);
        assert(driver.smoothing()==201&&!save(path,201,maximum));
        for(auto invalid:{"","-1","201","0.5","42 bad"}){
            std::ofstream(path)<<invalid;
            assert(load(path)==initial);
        }
    }
    auto pads=live_meter::read(path,true);
    assert(pads[0].low==200&&pads[1].high==1000);
    pads[0]={1,120,610,1};pads[1]={0,360,815,0};
    assert(live_meter::save(path,pads,true));
    auto restored=live_meter::read(path,true);
    assert(restored[0].dynamic==1&&restored[0].low==120&&restored[0].high==610);
    assert(!restored[1].enabled&&restored[1].high==815);
    assert(live_meter::read(path)[0].low==0);
    assert(live_meter::learn(restored[0],{50,50,51,52,52,52,52,53},false));
    assert(restored[0].low==72&&restored[0].high==610&&restored[1].low==360);
    assert(unlink(path.c_str())==0);
    assert(unlink((std::string(tmp)+"/frame-finger-meters-v6").c_str())==0);
    assert(rmdir(tmp)==0);
    std::cout<<"PASS slider geometry, live values, persistence and default\n";
}
