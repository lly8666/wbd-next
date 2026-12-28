use std::{env,path::PathBuf,process::Command};
fn main(){
    println!("cargo:rerun-if-changed=native/winxdp_tx.cpp");
    println!("cargo:rerun-if-changed=native/windivert_io.cpp");
    println!("cargo:rerun-if-changed=native/winxdp_tx_stall.hpp");
    println!("cargo:rerun-if-env-changed=WBD_XDP_SDK_INCLUDE");
    println!("cargo:rerun-if-env-changed=WBD_XDP_PRESSURE_LAB");
    if env::var_os("CARGO_FEATURE_WINXDP_TX_TRIAL").is_none()||
       env::var("CARGO_CFG_TARGET_OS").as_deref()!=Ok("windows"){return}
    assert_eq!(env::var("CARGO_CFG_TARGET_ENV").as_deref(),Ok("msvc"));
    let sdk=env::var("WBD_XDP_SDK_INCLUDE").expect("official XDP SDK include path");
    let out=PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let object=out.join("wbd_xdp_tx.obj");
    let library=out.join("wbd_xdp_tx.lib");
    let mut compiler=Command::new("cl.exe");
    compiler.args(["/nologo","/c","/O2","/MD","/std:c++17"]);
    if env::var_os("CARGO_FEATURE_WINXDP_NATIVE_TRIAL").is_some(){
        compiler.arg("/DWBD_XDP_NATIVE_TRIAL=1");
    }
    if env::var("WBD_XDP_PRESSURE_LAB").as_deref()==Ok("1"){
        compiler.arg("/DWBD_XDP_PRESSURE_LAB=1");
    }
    let ok=compiler.arg(format!("/I{sdk}")).arg(format!("/Fo{}",object.display()))
        .arg("native/winxdp_tx.cpp").status().expect("MSVC developer environment");
    assert!(ok.success(),"XDP SDK shim build");
    let ok=Command::new("lib.exe").arg("/nologo")
        .arg(format!("/OUT:{}",library.display())).arg(object)
        .status().expect("MSVC lib");
    assert!(ok.success(),"XDP SDK shim archive");
    println!("cargo:rustc-link-search=native={}",out.display());
    for l in ["ntdll","onecore","iphlpapi","ws2_32"]{println!("cargo:rustc-link-lib={l}")}
    println!("cargo:rustc-link-lib=static=wbd_xdp_tx");
    if env::var_os("CARGO_FEATURE_WINXDP_NATIVE_TRIAL").is_some(){
        let object=out.join("wbd_divert_io.obj");
        let library=out.join("wbd_divert_io.lib");
        let ok=Command::new("cl.exe").args(["/nologo","/c","/O2","/MD","/std:c++17","/EHsc"])
            .arg(format!("/Fo{}",object.display())).arg("native/windivert_io.cpp")
            .status().expect("MSVC WinDivert adapter");
        assert!(ok.success(),"WinDivert adapter build");
        let ok=Command::new("lib.exe").arg("/nologo").arg(format!("/OUT:{}",library.display()))
            .arg(object).status().expect("MSVC WinDivert archive");
        assert!(ok.success(),"WinDivert adapter archive");
        println!("cargo:rustc-link-lib=static=wbd_divert_io");
    }
}
