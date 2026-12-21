package org.wbdnext.rootclient;

final class RootKeepaliveRange {
    private RootKeepaliveRange() {}

    static int[] parse(String text) {
        if(text.isEmpty())return new int[]{0,0};
        if(!text.matches("[0-9]{1,4} *[-–] *[0-9]{1,4}"))throw invalid();
        String[] parts=text.split(" *[-–] *",2);
        int minimum=Integer.parseInt(parts[0]), maximum=Integer.parseInt(parts[1]);
        if(minimum==0)throw invalid();
        validate(minimum,maximum);
        return new int[]{minimum,maximum};
    }

    static void validate(int minimum,int maximum) {
        if(minimum==0&&maximum==0)return;
        if(minimum<1||maximum<minimum||maximum>3600)throw invalid();
    }

    private static IllegalArgumentException invalid() {
        return new IllegalArgumentException("请填写 1–3600 秒内的保活区间，例如 10-20。");
    }
    static void validateMode(String mode,int min,int max){
        validate(min,max);
        if(mode!=null&&mode.startsWith("game")&&max>30)
            throw new IllegalArgumentException("Game 保活最长 30 秒（现有服务端的空闲超时为 90 秒）");
    }
}
