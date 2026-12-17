package org.wbdnext.rootclient;

import android.content.Context;
import android.text.InputType;
import android.widget.ArrayAdapter;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.Spinner;
import android.widget.TextView;
import java.util.Properties;

/** Small ordinary form section to mount in the existing server settings pane. */
final class RootM0PreferenceFields {
    private static final String[] PRIORITIES = {"low", "normal", "high"};
    private static final String[] SCHEDULERS = {"flow-fair", "small-strict"};
    private final EditText bootstrap;
    private final TextView bootstrapLabel;
    private final Spinner priority, scheduler;

    RootM0PreferenceFields(Context context, LinearLayout parent) {
        bootstrap = new EditText(context);
        final String dnsLabel = "服务器域名启动 DNS（IPv4 / IPv6；留空用所选网络，不影响连接后应用）";
        bootstrap.setId(android.view.View.generateViewId());
        bootstrap.setHint(dnsLabel);
        bootstrap.setContentDescription("M0_BOOTSTRAP_DNS");
        bootstrap.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        bootstrap.setSingleLine(true);
        bootstrap.setSaveEnabled(false);
        bootstrapLabel=new TextView(context);
        bootstrapLabel.setText(dnsLabel);
        bootstrapLabel.setLabelFor(bootstrap.getId());
        parent.addView(bootstrapLabel);
        parent.addView(bootstrap);
        priority = spinner(context, parent, "客户端优先级", "M0_CLIENT_PRIORITY", new String[]{"低", "普通", "高"});
        scheduler = spinner(context, parent, "数据包调度", "M0_PACKET_SCHEDULER", new String[]{"流公平", "小包优先"});
        load(new Properties());
    }

    void bindPeer(EditText peer){
        peer.addTextChangedListener(new android.text.TextWatcher(){
            public void beforeTextChanged(CharSequence s,int start,int count,int after){}
            public void onTextChanged(CharSequence s,int start,int before,int count){showBootstrap(s.toString());}
            public void afterTextChanged(android.text.Editable s){}
        });
        showBootstrap(peer.getText().toString());
    }

    private void showBootstrap(String peer){
        peer=peer.trim();
        boolean domain=ServerAddress.valid(peer)&&!ServerAddress.isIPv4Literal(peer)&&
            !ServerAddress.isIPv6Literal(ServerAddress.canonical(peer));
        bootstrap.setVisibility(domain?android.view.View.VISIBLE:android.view.View.GONE);
        bootstrapLabel.setVisibility(bootstrap.getVisibility());
    }

    /** Read these three values alone. Older profiles inherit the old/default behavior. */
    void load(Properties p) {
        String dns = RootM0ConnectionOptions.canonicalBootstrap(p.getProperty(RootM0ConnectionOptions.BOOTSTRAP_DNS));
        String rank = RootM0ConnectionOptions.canonicalPriority(
            p.getProperty(RootM0ConnectionOptions.PRIORITY, RootM0ConnectionOptions.DEFAULT_PRIORITY));
        String order = RootM0ConnectionOptions.canonicalScheduler(
            p.getProperty(RootM0ConnectionOptions.SCHEDULER, RootM0ConnectionOptions.DEFAULT_SCHEDULER));
        bootstrap.setText(dns);
        priority.setSelection(index(PRIORITIES, rank));
        scheduler.setSelection(index(SCHEDULERS, order));
    }

    void storeInto(Properties p) {
        RootM0ConnectionOptions.writeAdvanced(p, bootstrap.getVisibility()==android.view.View.VISIBLE?bootstrap.getText().toString():"",
            PRIORITIES[priority.getSelectedItemPosition()], SCHEDULERS[scheduler.getSelectedItemPosition()]);
    }

    private static void label(Context context, LinearLayout parent, String value, int forId) {
        TextView label = new TextView(context);
        label.setText(value);
        label.setLabelFor(forId);
        parent.addView(label);
    }

    private static Spinner spinner(Context context, LinearLayout parent, String title, String a11y, String[] values) {
        Spinner s = new Spinner(context);
        s.setId(android.view.View.generateViewId());
        s.setContentDescription(a11y);
        s.setSaveEnabled(false);
        ArrayAdapter<String> a = new ArrayAdapter<>(context, android.R.layout.simple_spinner_item, values);
        a.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item);
        s.setAdapter(a);
        label(context, parent, title, s.getId());
        parent.addView(s);
        return s;
    }

    private static int index(String[] values, String chosen) {
        for (int i = 0; i < values.length; i++) if (values[i].equals(chosen)) return i;
        throw new IllegalArgumentException("未知配置选择");
    }
}
