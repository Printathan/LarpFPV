// SPDX-License-Identifier: GPL-3.0-or-later
// The sleigh uses the GT module. Check the physical model, actual preset
// selection, eye point and live / replay bridge together at each tick rate.
static int sleighCamera(const fpv_frame *frame) {
    const float eye[]={0,0,.840f};
    float offset[3];
    rotate(frame->rotation,eye,offset);
    for(int i=0;i<3;i++)
        CHECK(fabsf(frame->camera.position[i]-frame->position[i]-offset[i])<.001f);
    // Rust reconstructs this exact basis at the native sleigh's position.
    // Exercise real bridge samples during straight flight, banking and replay.
    ProjectedProps p = {0};
    project_props(frame,&frame->camera,&p);
    CHECK(p.prop_radius>0 && p.prop_tan>0 && isfinite(p.prop_tan));
    const float *columns[]={frame->camera.right,frame->camera.up,frame->camera.forward};
    for(int k=0;k<3;k++) {
        const float local[]={p.prop_axes[k],p.prop_axes[k+3],p.prop_axes[k+6]};
        float world[3];
        rotate(frame->rotation,local,world);
        for(int j=0;j<3;j++) CHECK(fabsf(world[j]-columns[k][j])<.0001f);
    }
    return 0;
}

static int sleighYaw(int navigation) {
    const float north[]={0,0,0,1}, start[]={0,0,.07f};
    sticks[0]=0; sticks[2]=sticks[4]=sticks[8]=-1;
    CHECK(fpv_drone_reset(g_drone,start,north)==FPV_OK);
    RUN(100);
    CHECK(fpv_recording_count()>=2); // Close the GT recording before the next arm.
    CHECK(fpv_drone_set_preset(g_drone,"santa-sleigh")==FPV_OK);
    RUN(2200); // Keep the GT reset outside the two-second pre-roll.
    sticks[4]=1; RUN(150);
    sticks[2]=.1f; RUN(2100);
    CHECK(sample.flags&FPV_DRONE_ARMED);
    CHECK(fabsf(sample.velocity[0])<.5f && fabsf(g_bridge.prop_hubs[10])<.02f);
    // Yaw right, let go, then turn back with Manual selected. The
    // transmitted bend is about local +Z in a right-handed XYZ frame.
    sticks[3]=1; RUN(600);
    CHECK(sample.camera.forward[0]>.6f && sample.velocity[0]>12);
    CHECK(g_bridge.prop_hubs[10]<-.30f && sample.angular_velocity[2]<-1.5f);
    CHECK(fabsf(sample.camera.right[2])<.03f && sleighCamera(&sample)==0);
    sticks[3]=.015f; RUN(650);
    CHECK(sample.camera.forward[0]>.75f && fabsf(g_bridge.prop_hubs[10])<.01f);
    sticks[5]=1; sticks[3]=-1; RUN(1150);
    CHECK(!memcmp(sample.osd,"INAV MANUAL",11));
    CHECK(sample.camera.forward[0]<-.5f && sample.velocity[0]<-12);
    CHECK(g_bridge.prop_hubs[10]>.30f && sample.angular_velocity[2]>1.5f);
    if (navigation) {
        // Hold yaw through north wrap and both autopilot modes.
        RUN(1850);
        sticks[6]=1; RUN(150);
        CHECK(!memcmp(sample.osd,"LOITER",6));
        float x=sample.position[0],y=sample.position[1];
        RUN(32000);
        CHECK(fabsf(hypotf(sample.position[0]-x,sample.position[1]-y)-55)<9);
        sticks[7]=1; RUN(42000);
        CHECK(!memcmp(sample.osd,"RTH ORBIT",9));
        CHECK(fabsf(hypotf(sample.position[0],sample.position[1])-55)<9);
    }
    sticks[5]=sticks[6]=sticks[7]=-1; RUN(300);
    CHECK(g_bridge.prop_hubs[10]>.15f);
    sticks[2]=sticks[4]=-1; RUN(50);
    CHECK(!(sample.flags&FPV_DRONE_ARMED) && fabsf(sample.angular_velocity[2])<.65f);
    sticks[3]=0;
    CHECK(fpv_drone_reset(g_drone,start,north)==FPV_OK);
    RUN(300);
    CHECK(fabsf(sample.camera.forward[0])<.01f && !g_bridge.prop_hubs[10]);
    fpv_recording *rec=NULL;
    fpv_recording_marker arm;
    // Several accelerated flights can share a wall-clock timestamp.
    // Select the longer sleigh recording explicitly.
    uint32_t count=fpv_recording_count();
    for(uint32_t j=0;j<count;++j) {
        char path[1024];
        fpv_recording_info info={.struct_size=sizeof info};
        CHECK(fpv_recording_path(j,path,sizeof path)==FPV_OK);
        CHECK(fpv_recording_open(path,&rec)==FPV_OK);
        CHECK(fpv_recording_get_info(rec,&info)==FPV_OK);
        if(info.duration>5.2 && !strcmp(info.quad,"Santa's Sleigh")) break;
        fpv_recording_close(rec);
        rec=NULL;
    }
    CHECK(rec);
    for(uint32_t k=0;;k++) {
        CHECK(fpv_recording_get_marker(rec,k,&arm)==FPV_OK);
        if(arm.kind==FPV_MARKER_ARM) break;
    }
    fpv_frame frame={.struct_size=sizeof frame};
    ProjectedProps props={0};
    CHECK(fpv_replay_sample(rec,arm.time+2.70,NULL,&frame)==FPV_OK);
    project_props(&frame,&frame.camera,&props);
    printf("Replay right at %.2fs flag %x omega %.3f bend %.3f\n",arm.time+2.70,frame.flags,frame.angular_velocity[2],props.prop_hubs[10]);
    CHECK(props.prop_hubs[10]<-.30f);
    CHECK(fpv_replay_sample(rec,arm.time+4.35,NULL,&frame)==FPV_OK);
    project_props(&frame,&frame.camera,&props);
    CHECK(props.prop_hubs[10]>.30f);
    fpv_recording_close(rec);
    puts("PASS: Sleigh yaw changes course, bends both ways and plays back.");
    return 0;
}

static int santaSession(int quiet) {
    const uint32_t mask=FPV_DRONE_CHUPITO | FPV_DRONE_MOJITO_GT | FPV_DRONE_SANTA_SLEIGH;
    const uint32_t sleigh=FPV_DRONE_CHUPITO | FPV_DRONE_SANTA_SLEIGH;
    const uint32_t flying=FPV_DRONE_ARMED | FPV_DRONE_WING_AIRBORNE;
    static const float north[]={0,0,0,1}, ground[]={0,0,.07f};
    CHECK(is_wing_preset("santa-sleigh"));
    RUN(400);
    CHECK(fpv_drone_set_preset(g_drone,"santa-sleigh")==FPV_OK);
    RUN(600);
    trace("parked sleigh");
    CHECK((sample.flags&mask)==sleigh && (g_bridge.prop_broken&0xf0000000u)==0xb0000000u);
    CHECK(g_bridge.prop_hubs[6]==0 && fabsf(sample.position[2]-.9f)<.012f);
    CHECK(!dot3(g_bridge.prop_hubs+8,g_bridge.prop_hubs+8));
    CHECK(sleighCamera(&sample)==0 && fabsf(sample.camera.forward[2]+.156434f)<.005f);
    CHECK(!memcmp(sample.osd+30+23,"SLEIGH",6));
    fpv_overlay_set_open(1);
    for(int i=0;i<8;i++) CHECK(fpv_overlay_render(.016f));
    fpv_overlay_set_open(0);
    CHECK(fpv_audio_configure(48000,2)==FPV_OK);
    fpv_audio_set_volume(0);
    RUN(50);
    CHECK(sample.flags&FPV_DRONE_SANTA_MUTED);
    fpv_audio_set_volume(1);
    sticks[4]=1; RUN(150);
    CHECK(!!(sample.flags&FPV_DRONE_SANTA_MUTED)==quiet);
    CHECK((sample.flags&flying)==FPV_DRONE_ARMED && sample.position[2]>1.48f);
    sticks[2]=.1f; RUN(2400);
    trace("sleigh climb");
    CHECK((sample.flags&flying)==flying && sample.position[1]>49 && sample.position[2]>1.3f);
    CHECK(g_bridge.prop_hubs[6]==1 && sample.motors[0].rpm==0);
    CHECK(!!(sample.flags&FPV_DRONE_SANTA_MUTED)==quiet);
    CHECK(sleighCamera(&sample)==0);
    float sound[960];
    CHECK(fpv_audio_read(sound,480)==480);
    for(int i=0;i<960;i++) CHECK(fabsf(sound[i])<1e-6f);
    float speed=sample.speed_kmh, phase=g_bridge.prop_hubs[7];
    CHECK(phase>=0 && phase<1);
    CHECK(fpv_drone_set_preset(g_drone,"tbs-mojito-gt")==FPV_ERROR_BUSY);
    sticks[0]=.65f; RUN(240);
    float bend2=dot3(g_bridge.prop_hubs+8,g_bridge.prop_hubs+8);
    CHECK(bend2>.0001f && bend2<=.385f);
    float bank=-sample.camera.right[2];
    CHECK(bank>.05f && sleighCamera(&sample)==0);
    CHECK(fabsf(remainderf(g_bridge.prop_hubs[7]-phase-.24f*1.8f,1.f))<.005f);
    sticks[0]=0; sticks[5]=sticks[8]=1; RUN(180);
    CHECK(!(sample.flags&FPV_DRONE_WING_LEDS_OFF) && (g_bridge.prop_broken&0xf0000000u)==0x90000000u);
    CHECK(!memcmp(sample.osd,"INAV MANUAL",11));
    sticks[5]=-1; sticks[6]=1; RUN(150);
    CHECK(!memcmp(sample.osd,"LOITER",6));
    sticks[7]=1; RUN(150);
    CHECK(!memcmp(sample.osd,"RTH",3));
    sticks[2]=sticks[4]=sticks[6]=sticks[7]=-1; RUN(100);
    CHECK((sample.flags&flying)==FPV_DRONE_WING_AIRBORNE && g_bridge.prop_hubs[6]==1);
    CHECK(fpv_drone_reset(g_drone,ground,north)==FPV_OK);
    RUN(350);
    CHECK(fpv_recording_count()==1);

    // When the active preset is the GT, replay still drives the team.
    CHECK(fpv_drone_set_preset(g_drone,"tbs-mojito-gt")==FPV_OK);
    RUN(600);
    trace("GT after sleigh");
    CHECK((sample.flags&mask)==(FPV_DRONE_CHUPITO | FPV_DRONE_MOJITO_GT));
    CHECK(fabsf(sample.position[2]-.069f)<.012f);
    fpv_recording *recording=NULL;
    CHECK(fpv_recording_open(NULL,&recording)==FPV_OK);
    fpv_recording_marker arm;
    CHECK(fpv_recording_get_marker(recording,0,&arm)==FPV_OK && arm.kind==FPV_MARKER_ARM);
    fpv_frame replay={.struct_size=sizeof replay};
    CHECK(fpv_replay_sample(recording,arm.time+2.75,NULL,&replay)==FPV_OK);
    CHECK((replay.flags&mask)==sleigh && replay.motors[0].rpm==0);
    CHECK(!!(replay.flags&FPV_DRONE_SANTA_MUTED)==quiet);
    fpv_audio_set_volume(0);
    CHECK(fpv_replay_sample(recording,arm.time+2.75,NULL,&replay)==FPV_OK);
    CHECK(replay.flags&FPV_DRONE_SANTA_MUTED);
    fpv_audio_set_volume(1);
    CHECK(fpv_replay_sample(recording,arm.time+2.75,NULL,&replay)==FPV_OK);
    CHECK(!!(replay.flags&FPV_DRONE_SANTA_MUTED)==quiet);
    CHECK(present_recording(&replay));
    CHECK((g_bridge.track.props.prop_broken&0xf0000000u)==0xb0000000u);
    CHECK(g_bridge.track.props.prop_hubs[6]==1 && sleighCamera(&replay)==0);
    CHECK(dot3(g_bridge.track.props.prop_hubs+8,g_bridge.track.props.prop_hubs+8)>.0001f);
    fpv_recording_close(recording);

    // Equal throttle gives the same cruise speed, but a roll input should
    // bank Santa more gradually than the GT.
    sticks[4]=1; RUN(150);
    sticks[2]=.1f; RUN(2400);
    float gtSpeed=sample.speed_kmh;
    CHECK(fabsf(gtSpeed-speed)<1.f && sample.motors[0].rpm>9500);
    sticks[0]=.65f; RUN(240);
    printf("speed km/h %.2f GT %.2f, bank sine %.3f GT %.3f\n",speed,gtSpeed,bank,-sample.camera.right[2]);
    CHECK(bank<-.9f*sample.camera.right[2]);
    CHECK(sleighYaw(quiet)==0);
    CHECK(fpv_drone_delete(g_drone)==FPV_OK);

    // A cold F2 spawn can initially have just the small launch contact
    // beneath the midpoint, before the probes see the runner tracks.
    CHECK(fpv_static_surfaces_clear()==FPV_OK);
    g_planes[0]=(WorldPlane){.normal={0,0,1},.radius=.22f};
    g_plane_count=1;
    g_have_world=1;
    fpv_world_set_raycast_callback_ex(raycast_ex,NULL);
    fpv_drone_desc desc;
    fpv_drone_desc_defaults(&desc);
    desc.position[2]=.02f;
    desc.preset="santa-sleigh";
    CHECK(fpv_drone_create(&desc,&g_drone)==FPV_OK);
    sticks[0]=0; sticks[2]=sticks[4]=-1;
    RUN(1000);
    trace("launch disc");
    CHECK(fabsf(sample.position[2]-.90f-g_surface_margin)<.015f);
    CHECK(sleighCamera(&sample)==0 && (sample.flags&mask)==sleigh);
    CHECK(fpv_drone_delete(g_drone)==FPV_OK);
    fpv_global_terminate();
    puts("PASS: Santa's eye view, lighting, silent motors, stride, replay and GT flight comparison.");
    return 0;
}
