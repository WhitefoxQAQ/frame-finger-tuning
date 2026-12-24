const auto tr=[&](const char* zh,const char* en){return std::string(chinese?zh:en);};
if(!onlyMeters){
    guide::action(cr,buttons,702,26,24,230,60,tr(cj("返回快速校准","簡単設定に戻る"),"Quick setup"));
    guide::fit(cr,288,67,555,36,tr(cj("无名指与小指 · 分指校准","薬指と小指の連動を調整"),"Ring & pinky calibration"));
    guide::action(cr,buttons,708,866,24,308,60,curlMode==13?tr(cj("五指映射 · 已开","全指のマッピング · オン"),"All fingers · On"):tr(cj("开启五指映射","全指のマッピングをオン"),"Map all fingers"),curlMode==13?2:0);
    guide::box(cr,26,108,1148,123,18,.09,.145,.19);
    guide::fit(cr,52,155,1094,26,tr(cj("先完成张手和握紧校准。仍有跟动时，再做以下两步。","まず指を開いてから握る調整を行い、まだ連動する場合だけ次の 2 手順を行います。"),"Finish open hand and grip first. Try these steps if the fingers still move together."));
    guide::fit(cr,52,200,1094,22,tr(cj("无名指稍靠上，小指稍靠下。轻贴到位即可，不要用力挤压。可单手或双手进行。","薬指は少し上、小指は少し下に置き、軽く触れます。片手でも両手でも測定できます。"),"Ring slightly higher, pinky lower. Touch without squeezing. Use one or both hands."),.65,.85,.89);
    for(int i=0;i<2;++i){int x=26+584*i;
        guide::box(cr,x,252,564,247,18,.092,.137,.185);
        guide::fit(cr,x+25,301,510,29,i?tr(cj("02   只弯小指","02   小指だけ曲げる"),"02   Pinky only"):tr(cj("01   只弯无名指","01   薬指だけ曲げる"),"01   Ring only"));
        guide::fit(cr,x+25,348,511,23,i?tr(cj("小指靠下贴住握把，无名指离开。","小指を下側に当て、薬指は離します。"),"Touch lower with pinky. Keep ring clear."):tr(cj("无名指靠上贴住握把，小指离开。","薬指を上側に当て、小指は離します。"),"Touch higher with ring. Keep pinky clear."),.81,.89,.95);
        guide::fit(cr,x+25,382,514,19,i?tr(cj("两步均通过后，按该手的实测串扰修正。","両方成功すると、その手の連動を補正します。"),"Both steps must pass to use measured correction."):tr(cj("2 秒准备，保持 1.5 秒。另一只手可放松。","準備 2 秒、保持 1.5 秒。反対の手は楽にします。"),"Prepare for 2 s. Hold for 1.5 s. Rest the other hand."),.64,.78,.87);
        bool second=pairDraft[0].steps||pairDraft[1].steps;
        guide::action(cr,buttons,703+i,x+25,411,514,63,i?tr(cj("采集小指","小指を測定"),"Measure pinky"):tr(cj("采集无名指","薬指を測定"),"Measure ring"),second==bool(i)?1:0);
    }
    if(notifying)guide::banner(cr,localized(message),guide::problem(localized(message)),877);
    else if(!(effectiveMode()&4))guide::banner(cr,tr(cj("当前使用原生手骨。点右上角开启五指映射。","標準の手を使用中です。右上で全指のマッピングをオンにしてください。"),"Native fingers. Enable finger mapping at the top right."),true,877);
    else if(!profile.requested||!betaStatus.on)guide::banner(cr,tr(cj("请返回快速校准，开启补偿并唤醒手柄。","簡単設定で補正をオンにし、コントローラーを起動してください。"),"Enable correction in Quick setup and wake controllers."),true,877);
    else guide::banner(cr,tr(cj("蓝条是电容，绿条是实际输出。分指校准只在使用电容时生效。","青は静電容量、緑は出力。連動補正は静電容量入力のみに適用します。"),"Blue shows capacitance, green shows output. Separation applies to capacitive input only."),false,877);
    guide::action(cr,buttons,705,26,968,370,63,tr(cj("应用 25% 死区预设","不感帯を 25% に設定"),"Apply 25% deadzone"),pairCfg[0].mode==1&&pairCfg[1].mode==1&&separation::isPreset(profile,0)&&separation::isPreset(profile,1)?2:0);
    guide::action(cr,buttons,706,415,968,370,63,tr(cj("使用已测结果","測定結果を使用"),"Use measurements"),pairCfg[0].mode==2||pairCfg[1].mode==2?2:0);
    guide::action(cr,buttons,707,804,968,370,63,tr(cj("关闭分指修正","連動補正をオフ"),"Turn separation off"),!pairCfg[0].mode&&!pairCfg[1].mode?2:0);
    guide::fit(cr,28,1082,1135,20,tr(cj("切换模式会保留测量结果。重新归零或调整满触后，如提示重测，请再做两步。","モードを変えても結果は残ります。再測定の表示が出たら 2 手順をやり直してください。"),"Saved measurements are kept. Repeat both steps if the calibration range changes."),.65,.78,.87,true);
}
for(int side=0;side<2;++side){
    const int x=26+584*side,mode=live[56+side];const auto& h=pairCfg[side];
    auto pct=[](int n){return n<0?std::string("—"):std::to_string((n+5)/10)+"%";};
    guide::box(cr,x,527,564,330,17,.092,.137,.185);
    guide::fit(cr,x+25,573,165,27,side?tr(cj("右手","右手"),"Right hand"):tr(cj("左手","左手"),"Left hand"));
    auto state=mode<0?tr(cj("等待输入","入力待ち"),"Waiting"):mode==3?tr(cj("基础校准 · 请重测","基本調整 · 要再測定"),"Basic · Retest"):mode==2?tr(cj("实测修正中","測定値で補正中"),"Measured"):mode==1?tr(cj("使用精调死区","設定した不感帯"),"Fine tuning deadzones"):tr(cj("未应用分指修正","連動補正なし"),"Correction inactive");
    guide::fit(cr,x+240,570,300,22,state,.47,.89,.78);
    for(int j=0;j<2;++j){const int y=608+j*80;
        guide::fit(cr,x+25,y+25,94,22,j?tr(cj("小指","小指"),"Pinky"):tr(cj("无名指","薬指"),"Ring"));
        for(int row=0;row<2;++row){int v=row?live[16*side+11+3*j]:live[16*side+10+3*j];double top=y+row*26;
            guide::box(cr,x+133,top,306,13,5,.16,.22,.28);
            if(v>0){double w=306*v/1000.;guide::box(cr,x+133,top,w,13,std::min(5.,w/2),row?.32:.27,row?.9:.65,row?.74:.99);}
            guide::fit(cr,x+461,top+13,82,20,pct(v),row?.45:.51,row?.96:.75,row?.76:1.);
        }
    }
    auto note=pairDraft[side].steps?tr(cj("无名指已采集 · 下一步只弯小指","薬指を測定済み · 次は小指だけ曲げます"),"Ring captured · Now bend only pinky"):h.saved?tr(cj("跟动量   无名指带动小指 ","連動率   薬指から小指 "),"Leak   Ring to pinky ")+pct(h.leak[0])+tr(cj("   /   小指带动无名指 ","   /   小指から薬指 "),"   /   Pinky to ring ")+pct(h.leak[1]):tr(cj("尚未测量 · 可直接使用简易模式","未測定 · 簡易モードを使用できます"),"No measurement · Simple mode is available");
    guide::fit(cr,x+25,811,514,20,note,.76,.86,.91);
}
