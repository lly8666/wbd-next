"""Strict original launcher UI visibility. No Connect/root consent is invoked."""
from m0_android_root_fixture import MODE_UI_LABELS, app_nodes, bounds, click, click_tab, find_view, guest, window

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


TRANSPORT_CONTRACT=(("normal",False,False),("fec-fixed",True,False),
                    ("game4",False,True),("game4-fixed",True,True))
TRANSPORT_STAGES=("ADVANCED_DISCOVERY","ADVANCED_BUTTON","ADVANCED_OPEN_READBACK",
                  "MODE_SPINNER","MODE_MENU_ITEM","MODE_SELECTED_READBACK",
                  "CONNECTION_PAGE_READBACK","SETTINGS_PAGE_READBACK",
                  "FEC_VISIBILITY","GAME4_COPY_VISIBILITY","COMPLETE")


def role_view(predicate,scroll=False):
    for direction in (0,1,-1) if scroll else (0,):
        previous=None
        for _ in range(12 if direction else 1):
            nodes=app_nodes(window())
            matches=[n for n in nodes if predicate(n)]
            if len(matches)==1:
                return matches[0]
            if matches:
                raise AssertionError("UI role is ambiguous")
            panes=[n for n in nodes if n.get("scrollable")=="true"]
            signature=tuple((n.get("class"),n.get("bounds"),n.get("content-desc"),n.get("text")) for n in nodes)
            if not panes or not direction or signature==previous:
                break
            previous=signature
            x0,y0,x1,y1=max(map(bounds,panes),key=lambda v:(v[2]-v[0])*(v[3]-v[1]))
            x=x0+(x1-x0)*9//10
            lo,hi=y0+(y1-y0)//5,y0+(y1-y0)*4//5
            guest("input","swipe",x,hi if direction==1 else lo,x,lo if direction==1 else hi,280)
    raise AssertionError("expected UI role not found")


def control_role(name,klass):
    return lambda n:n.get("content-desc")==name and n.get("class")==klass and n.get("enabled")=="true"


def advanced_anchor(nodes):
    return any(control_role("M0_RECORD_CIPHER","android.widget.Spinner")(n) or
               (n.get("class")=="android.widget.TextView" and n.get("text")=="加密算法") for n in nodes)


def choose_transport_mode(mode,result):
    result.update(mode=mode,stage="MODE_SPINNER")
    click_tab("连接")
    spinner=control_role("M0_TRANSPORT_MODE","android.widget.Spinner")
    node=role_view(spinner,scroll=True)
    labels=MODE_UI_LABELS[mode]
    if not any(n.get("text") in labels for n in node.iter("node")):
        click(node)
        result["stage"]="MODE_MENU_ITEM"
        click(role_view(lambda n:n.get("text") in labels and n.get("enabled")=="true" and
                        n.get("class") in ("android.widget.CheckedTextView","android.widget.TextView")))
    result["stage"]="MODE_SELECTED_READBACK"
    node=role_view(spinner,scroll=True)
    assert any(n.get("text") in labels for n in node.iter("node"))


def qualify_transport_ui(all_modes=False):
    # No Connect, no authentication, no credential I/O. Publish the exact
    # smallest named stage along with already completed mode observations.
    result={"status":"FAIL","stage":"ADVANCED_DISCOVERY","mode":"NONE","transport":{}}
    try:
        settings=page_nodes("设置")
        if not advanced_anchor(settings):
            result["stage"]="ADVANCED_BUTTON"
            click_tab("设置")
            button=role_view(lambda n:n.get("class")=="android.widget.Button" and n.get("enabled")=="true" and
                            (n.get("content-desc")=="M0_ADVANCED_TRANSPORT_TOGGLE" or
                             n.get("text")=="高级传输"),scroll=True)
            click(button)
            result["stage"]="ADVANCED_OPEN_READBACK"
            assert advanced_anchor(page_nodes("设置"))
        extra=(("fec-auto",False,False),("game2",False,False),("game2-fixed",True,False))
        for mode,fec,copy in TRANSPORT_CONTRACT+(extra if all_modes else ()):
            choose_transport_mode(mode,result)
            result["stage"]="CONNECTION_PAGE_READBACK"
            connect=page_nodes("连接")
            assert control(connect,"M0_TRANSPORT_MODE")
            result["stage"]="SETTINGS_PAGE_READBACK"
            settings=page_nodes("设置")
            assert advanced_anchor(settings)
            result["stage"]="FEC_VISIBILITY"
            visible_fec=control(connect+settings,"M0_FEC_PROFILE")
            assert bool(visible_fec)==fec and all(control_role("M0_FEC_PROFILE","android.widget.Spinner")(n)
                                                 for n in visible_fec)
            result["stage"]="GAME4_COPY_VISIBILITY"
            visible_copy=control(connect+settings,"M0_GAME4_COPY_SCHEDULE")
            assert bool(visible_copy)==copy and all(control_role("M0_GAME4_COPY_SCHEDULE","android.widget.Spinner")(n)
                                                   for n in visible_copy)
            result["transport"][mode]={"fixed_profile":fec,"game4_copy_schedule":copy}
        result.update(status="PASS",stage="COMPLETE")
    except (AssertionError,RuntimeError,TimeoutError,ValueError):
        pass
    return result


def qualify_clean_ui():
    stages={"status":"FAIL"}
    try:
        stages["phase"]="TRANSPORT_VISIBILITY"
        transport=qualify_transport_ui()
        stages["transport_steps"]=transport
        stages["transport"]=transport["transport"]
        assert transport["status"]=="PASS"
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


DNS_MODE_IDS={
    "system":"M0_SYSTEM_DNS",
    "tunnel":"M0_APP_DNS_TUNNEL",
    "direct":"M0_APP_DNS_DIRECT",
    "domain":"M0_APP_DNS_DOMAIN",
}
DNS_OPTION_IDS={
    "tunnel_ip":"M0_APP_DNS_TUNNEL_IP",
    "direct_ip":"M0_APP_DNS_DIRECT_IP",
    "follow_network":"M0_APP_DNS_FOLLOW_NETWORK",
    "official_rules":"M0_APP_DNS_OFFICIAL_RULES",
    "import_rules":"M0_APP_DNS_IMPORT_RULES",
}


def qualify_managed_dns_ui(expect_capable):
    # UI-only: don't import/download rules, mutate Android Private DNS,
    # request root or connect. Capability is supplied independently of what
    # the XML happens to show, so a missing product feature isn't a pass.
    result={"status":"FAIL","stage":"CAPABILITY_VISIBILITY","expected_capability":expect_capable,"modes":{}}
    try:
        apps=page_nodes("应用")
        chooser=control(apps,"M0_APP_DNS_MODE")
        assert bool(chooser)==expect_capable
        if not expect_capable:
            info=control(apps,DNS_MODE_IDS["system"])
            assert info and all(n.get("class")=="android.widget.TextView" and n.get("clickable")=="false" for n in info)
            assert not any(control(apps,i) for i in tuple(DNS_MODE_IDS.values())[1:]+tuple(DNS_OPTION_IDS.values()))
            result.update(status="PASS",stage="COMPLETE",read_only_system_policy=True)
            return result
        expectations={"system":set(),"tunnel":{"tunnel_ip"},"direct":{"direct_ip","follow_network"},
                      "domain":set(DNS_OPTION_IDS)}
        click_tab("应用")
        system=role_view(control_role(DNS_MODE_IDS["system"],"android.widget.RadioButton"),scroll=True)
        assert system.get("checked")=="true"
        for mode,expected in expectations.items():
            result.update(mode=mode,stage="POLICY_SELECTION")
            click_tab("应用")
            radio=control_role(DNS_MODE_IDS[mode],"android.widget.RadioButton")
            chosen=role_view(radio,scroll=True)
            if chosen.get("checked")!="true":
                click(chosen)
            assert role_view(radio,scroll=True).get("checked")=="true"
            result["stage"]="POLICY_FIELDS"
            if mode in ("direct","domain"):
                follow=control_role(DNS_OPTION_IDS["follow_network"],"android.widget.CheckBox")
                if role_view(follow,scroll=True).get("checked")=="true":
                    click(role_view(follow,scroll=True))
            pane=page_nodes("应用")
            assert control(pane,"M0_APP_DNS_MODE")
            shown={name for name,ident in DNS_OPTION_IDS.items() if control(pane,ident)}
            assert shown==expected
            result["modes"][mode]={"visible_fields":sorted(shown)}
            if mode in ("direct","domain"):
                result["stage"]="FOLLOW_NETWORK_FIELDS"
                click(role_view(follow,scroll=True))
                assert role_view(follow,scroll=True).get("checked")=="true"
                pane=page_nodes("应用")
                shown={name for name,ident in DNS_OPTION_IDS.items() if control(pane,ident)}
                assert shown==expected-{"direct_ip"}
                result["modes"][mode]["follow_network_hides_manual_ip"]=True
                click(role_view(follow,scroll=True))
        result["stage"]="DOMAIN_PROFILE_SAVE_REOPEN"
        from m0_android_root_fixture import ui_profile_roundtrip
        click_tab("应用")
        edit(DNS_OPTION_IDS["tunnel_ip"],"198.19.79.53")
        edit(DNS_OPTION_IDS["direct_ip"],"192.0.2.53")
        profile=ui_profile_roundtrip()
        assert profile["saved"] and profile["reopened"]
        click_tab("应用")
        domain=role_view(control_role(DNS_MODE_IDS["domain"],"android.widget.RadioButton"),scroll=True)
        assert domain.get("checked")=="true"
        assert role_view(control_role(DNS_OPTION_IDS["tunnel_ip"],"android.widget.EditText"),scroll=True).get("text")=="198.19.79.53"
        assert role_view(control_role(DNS_OPTION_IDS["direct_ip"],"android.widget.EditText"),scroll=True).get("text")=="192.0.2.53"
        result["domain_profile_save_reopen"]=True
        result.update(status="PASS",stage="COMPLETE")
    except (AssertionError,RuntimeError,TimeoutError,ValueError):
        pass
    return result


def qualify_managed_dns_persistence():
    """Isolated H3047 launcher, exact synthetic form and actual named-slot reload."""
    import m0_android_root_fixture as f
    apps="应用"
    servers="服务器"
    peer="owned-fixture.m0.test"
    label="H3047-DNS-Persistence"
    startup="192.0.2.54"
    direct="192.0.2.53"
    tunnel="198.51.100.53"
    result={"status":"FAIL","stage":"PREPARE_SERVER","root_connection_attempted":False}

    def select(mode):
        click_tab(apps)
        test=control_role(DNS_MODE_IDS[mode],"android.widget.RadioButton")
        node=role_view(test,scroll=True)
        if node.get("checked")!="true":
            click(node)
        assert role_view(test,scroll=True).get("checked")=="true"

    def verify_mode(mode,expected):
        nodes=page_nodes(apps)
        assert {n for n,key in DNS_OPTION_IDS.items() if control(nodes,key)}==set(expected)
        role=control_role(DNS_MODE_IDS[mode],"android.widget.RadioButton")
        chosen=role_view(role,scroll=True)
        assert chosen.get("checked")=="true"

    def verify_field(key,value):
        assert role_view(control_role(key,"android.widget.EditText"),scroll=True).get("text")==value

    def save_and_reopen():
        click(find_view("M0_PROFILE_SAVE",scroll=True))
        f.wait_for(lambda:any("已保存槽位1："+label in n.get("text","")
                             for n in app_nodes(window())),8,"original Save did not finish")
        guest("am","force-stop",f.PACKAGE)
        f.launch_menu()
        click_tab(servers)
        click(find_view("M0_PROFILE_RELOAD",scroll=True))
        assert find_view("M0_PROFILE_NAME",scroll=True).get("text")==label
        click_tab(servers)
        verify_field("M0_BOOTSTRAP_DNS",startup)

    def set_editor(key,value,stage,masked=False):
        locator=control_role(key,"android.widget.EditText")
        result["stage"]=stage+"_LOCATE"
        node=role_view(locator,scroll=True)
        result["stage"]=stage+"_FOCUS"
        click(node)
        f.wait_for(lambda:any(locator(n) and n.get("focused")=="true"
                              for n in app_nodes(window())),6,"editor did not focus")
        result["stage"]=stage+"_INPUT"
        guest("input","keycombination","KEYCODE_CTRL_LEFT","KEYCODE_A")
        guest("input","text",value.replace(" ","%s"))
        if "mInputShown=true" in guest("dumpsys","input_method",timeout=12):
            guest("input","keyevent","KEYCODE_BACK")
        if not masked:
            result["stage"]=stage+"_READBACK"
            f.wait_for(lambda:any(locator(n) and n.get("text")==value
                                  for n in app_nodes(window())),7,"editor value did not read back")

    try:
        result["stage"]="PREPARE_SERVER_TAB"
        click_tab(servers)
        # Use the exact ordinary controls shared with ui_profile_roundtrip.
        # Look up the input role, not a same-text heading or display label.
        for key,value in (("PROFILE_NAME",label),("SERVER_ADDRESS",peer),("SERVER_SNI","owned-fixture.m0.test"),
                          ("USERNAME","bench"),("PASSWORD","fixture-only-pass"),("ROUTE_KEY","Abc12345")):
            set_editor("M0_"+key,value,"PREPARE_"+key,masked=key in ("PASSWORD","ROUTE_KEY"))
        click_tab(servers)
        set_editor("M0_BOOTSTRAP_DNS",startup,"PREPARE_BOOTSTRAP_DNS")
        result["stage"]="DOMAIN_CONFIG"
        select("domain")
        follow=role_view(control_role(DNS_OPTION_IDS["follow_network"],"android.widget.CheckBox"),scroll=True)
        if follow.get("checked")=="true":
            click(follow)
        click_tab(apps)
        set_editor(DNS_OPTION_IDS["tunnel_ip"],tunnel,"DOMAIN_TUNNEL_IP")
        set_editor(DNS_OPTION_IDS["direct_ip"],direct,"DOMAIN_DIRECT_IP")
        result["stage"]="DOMAIN_SAVE_REOPEN"
        save_and_reopen()
        verify_mode("domain",DNS_OPTION_IDS)
        click_tab(apps)
        verify_field(DNS_OPTION_IDS["tunnel_ip"],tunnel)
        verify_field(DNS_OPTION_IDS["direct_ip"],direct)
        result["domain_custom_fields_reopened"]=True

        result["stage"]="SYSTEM_SAVE_REOPEN"
        select("system")
        save_and_reopen()
        verify_mode("system",())
        result["system_hides_inactive_fields"]=True
        result["stage"]="TUNNEL_RESTORE_AND_SAVE"
        select("tunnel")
        verify_mode("tunnel",("tunnel_ip",))
        click_tab(apps)
        verify_field(DNS_OPTION_IDS["tunnel_ip"],tunnel)
        save_and_reopen()
        verify_mode("tunnel",("tunnel_ip",))
        result["tunnel_value_survived_system"]=True

        result["stage"]="DIRECT_RESTORE"
        select("direct")
        verify_mode("direct",("direct_ip","follow_network"))
        click_tab(apps)
        verify_field(DNS_OPTION_IDS["direct_ip"],direct)
        result["direct_value_survived_system_and_tunnel"]=True
        result["startup_resolver_independent"]=True
        result.update(status="PASS",stage="COMPLETE")
    except (AssertionError,RuntimeError,TimeoutError,ValueError):
        pass
    return result
