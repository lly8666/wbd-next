"""Strict original launcher UI visibility. No Connect/root consent is invoked."""
from m0_android_root_fixture import app_nodes, bounds, click, click_tab, find_view, guest, spinner_value, window

LEGACY_WORDS=("全部隧道 DNS","全部直连 DNS","CN 分流 DNS","直连 DNS IPv4","隧道 DNS IPv4",
              "直连 DNS 跟随","应用 TCP DNS","系统 DNS 接管","IPv6 DNS 接管")


def page_nodes(tab):
    # showPage resets to top. Traverse overlapping bounded viewports and
    # actually reach bottom before checking that a control is absent.
    click_tab(tab)
    found={}
    previous=None
    for _ in range(14):
        nodes=app_nodes(window())
        key=lambda n:(n.get("text"),n.get("content-desc"),n.get("class"),n.get("bounds"))
        signature=tuple(key(n) for n in nodes)
        found.update((key(n),n) for n in nodes)
        panes=[n for n in nodes if n.get("scrollable")=="true"]
        if not panes or signature==previous:
            return tuple(found.values())
        previous=signature
        x0,y0,x1,y1=max(map(bounds,panes),key=lambda v:(v[2]-v[0])*(v[3]-v[1]))
        h=y1-y0
        # A swipe along the right margin avoids focus / nested edit controls.
        guest("input","swipe",x0+(x1-x0)*9//10,y0+h*4//5,x0+(x1-x0)*9//10,y0+h//5,280)
    raise AssertionError("strict UI scan did not reach page bottom")


def control(nodes,name):
    return [n for n in nodes if n.get("content-desc")==name]


def edit(name,value):
    click(find_view(name,scroll=True))
    guest("input","keycombination","KEYCODE_CTRL_LEFT","KEYCODE_A")
    guest("input","text",value)
    if "mInputShown=true" in guest("dumpsys","input_method",timeout=12):
        guest("input","keyevent","KEYCODE_BACK")
    assert find_view(name,scroll=True).get("text")==value,("editor did not update",name)


def visible_controls(mode,fec,copy):
    click_tab("连接")
    node=find_view("M0_TRANSPORT_MODE",scroll=True)
    if not any(n.get("text")==mode for n in node.iter("node")):
        click(node)
        click(find_view(mode))
    spinner_value("M0_TRANSPORT_MODE",mode)
    connect=page_nodes("连接")
    settings=page_nodes("设置")
    visible_fec=control(connect+settings,"M0_FEC_PROFILE")
    visible_copy=control(connect+settings,"M0_GAME4_COPY_SCHEDULE")
    assert bool(visible_fec)==fec and bool(visible_copy)==copy,("wrong visible transport options",mode)
    if fec:
        assert all(n.get("enabled")=="true" for n in visible_fec)
    if copy:
        assert all(n.get("enabled")=="true" for n in visible_copy)
    return {"fixed_profile":fec,"game4_copy_schedule":copy}


def qualify_clean_ui():
    stages={"status":"FAIL"}
    try:
        stages["phase"]="TRANSPORT_VISIBILITY"
        # Game4 copy policy belongs to the Settings advanced card. Open
        # it via the normal control before asserting mode-dependent visibility.
        click_tab("设置")
        toggle=find_view("高级传输",scroll=True)
        assert toggle.get("class")=="android.widget.Button"
        click(toggle)
        stages["transport"]={mode:visible_controls(mode,fec,copy)
            for mode,fec,copy in (("normal",False,False),("fec-fixed",True,False),
                                  ("game4",False,True),("game4-fixed",True,True))}
        stages["phase"]="ROUTING_VISIBILITY"
        click_tab("应用")
        assert find_view("M0_ALL_APPS",scroll=True).get("checked")=="true"
        click(find_view("M0_ROUTE_FULL",scroll=True))
        click_tab("应用")
        assert find_view("M0_ROUTE_FULL",scroll=True).get("selected")=="true"
        assert not control(page_nodes("应用"),"M0_DIRECT_CIDRS")
        click(find_view("M0_ROUTE_SPLIT",scroll=True))
        click_tab("应用")
        assert find_view("M0_ROUTE_SPLIT",scroll=True).get("selected")=="true"
        editor=find_view("M0_DIRECT_CIDRS",scroll=True)
        assert editor.get("class")=="android.widget.EditText" and editor.get("enabled")=="true"
        stages["routing"]={"all_apps_default":True,"full_hides_cidrs":True,"split_exposes_cidrs":True}

        stages["phase"]="SYSTEM_DNS_VISIBILITY"
        apps=page_nodes("应用")
        settings=page_nodes("设置")
        dns={n.get("text") for n in control(apps+settings,"M0_SYSTEM_DNS")}
        assert len(dns)==1 and next(iter(dns)).startswith("跟随 Android 解析设置；私人 DNS 不变。")
        assert all(n.get("class")=="android.widget.TextView" and n.get("clickable")=="false"
                   for n in control(apps+settings,"M0_SYSTEM_DNS"))
        for n in apps+settings:
            visible=(n.get("text") or "")+" "+(n.get("content-desc") or "")
            assert not any(v in visible for v in LEGACY_WORDS),"old DNS control visible"
        stages["system_dns"]={"one_read_only_policy":True,"legacy_controls_visible":False}

        stages["phase"]="BOOTSTRAP_VISIBILITY"
        click_tab("服务器")
        edit("M0_SERVER_ADDRESS","2001:db8::71")
        assert not control(page_nodes("服务器"),"M0_BOOTSTRAP_DNS")
        edit("M0_SERVER_ADDRESS","owned-fixture.m0.test")
        field=find_view("M0_BOOTSTRAP_DNS",scroll=True)
        assert field.get("class")=="android.widget.EditText" and field.get("enabled")=="true"
        edit("M0_BOOTSTRAP_DNS","198.19.79.53")
        edit("M0_SERVER_ADDRESS","192.0.2.71")
        assert not control(page_nodes("服务器"),"M0_BOOTSTRAP_DNS")
        stages["bootstrap"]={"ipv6_literal_hidden":True,"ipv4_literal_hidden":True,"hostname_editable":True}
        stages.update(status="PASS",phase="COMPLETE")
    except (AssertionError,RuntimeError,TimeoutError,ValueError):
        # Only these fixed status/phase labels leave the runner, never the UI
        # hierarchy, profile fields, exact endpoints, or exception strings.
        pass
    return stages
