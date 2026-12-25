#pragma once
#include <string_view>
namespace frame_compat_ui {
enum class Command { None, Observe, Activate };
// UI intent only: the native controller independently revalidates everything.
// A saved ON preference is the same intent as clicking ON. OFF never attaches.
class Flow {
    // One poll per second. The driver accepts a request for 1.5 seconds,
    // so a stalled SteamVR frame can miss it. Retry only in the same
    // eligible state. A failed write must not alter the user's preference.
    unsigned waitingPolls_=0;
    bool observationSent_=false, activationSent_=false;
public:
    Command next(std::string_view verdict, bool requested) {
        if(verdict=="waiting"){
            observationSent_=false;
            activationSent_=false;
        }
        if(!requested)return Command::None;
        if(verdict=="structurally_compatible" || (verdict=="verified" && observationSent_)){
            if(++waitingPolls_>=4){
                if(verdict=="structurally_compatible")observationSent_=activationSent_=false;
                else activationSent_=false;
                waitingPolls_=0;
            }
        }else waitingPolls_=0;
        if(verdict=="structurally_compatible"&&!observationSent_){
            waitingPolls_=0;observationSent_=true;return Command::Observe;
        }
        if(verdict=="verified"&&observationSent_&&!activationSent_){
            waitingPolls_=0;activationSent_=true;return Command::Activate;
        }
        return Command::None;
    }
    // Publishing the current intent does not own the persistent profile.
    // On an I/O failure the existing retry interval still applies.
    template<class Profile,class SaveLive,class Send>
    static int publish(const Profile& current,SaveLive saveLive,Send send){
        if(!saveLive(current))return 1;
        return send()?0:2;
    }
};
}
