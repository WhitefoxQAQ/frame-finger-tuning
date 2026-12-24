#pragma once
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <fstream>
#include <string>
#include <unistd.h>

namespace finger_smoothing {
constexpr int initial=75,maximum=200,initialSpread=50;
inline constexpr int limit(bool spread){return spread?100:maximum;}
constexpr double left=346, right=910, y=1075, spreadY=1149;
constexpr double spreadRight=719.;
inline int nextMode(int n){return n==0?2:n==2?1:0;}
inline int percent(double x,bool spread=false){
    return int(std::lround(std::clamp((x-left)/((spread?spreadRight:right)-left),0.,1.)*limit(spread)));
}
inline bool hit(double x,double py,double y=finger_smoothing::y){
    return x>=left-20&&x<=(y==spreadY?spreadRight:right)+20&&py>=y-32&&py<=y+32;
}
inline int load(const std::string& path,int fallback,int maxValue=100){
    std::ifstream in(path);int value=0;std::string extra;
    return (in>>value)&&value>=0&&value<=maxValue&&!(in>>extra)?value:fallback;
}
inline int load(const std::string& path){return load(path,initial,maximum);}
inline int loadMode(const std::string& path){
    const int n=load(path,0);
    return n<=2?n:0;
}
inline bool save(const std::string& path,int value,int maxValue=100){
    if(value<0||value>maxValue)return false;
    std::string tmp=path+".tmp-XXXXXX";
    int fd=mkstemp(tmp.data());if(fd<0)return false;
    const auto text=std::to_string(value)+"\n";
    bool ok=write(fd,text.data(),text.size())==static_cast<ssize_t>(text.size());
    if(close(fd)!=0)ok=false;
    if(ok&&std::rename(tmp.c_str(),path.c_str())==0)return true;
    unlink(tmp.c_str());return false;
}
}
