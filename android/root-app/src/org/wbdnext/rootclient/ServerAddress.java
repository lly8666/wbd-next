package org.wbdnext.rootclient;

// Pure cold input grammar. Never resolve a name in the Android UI or
// via the unselected/default Network. The transport owns resolution.
final class ServerAddress {
    private ServerAddress(){}
    static boolean isIPv4Literal(String value){
        if(value==null)return false;
        String[] parts=value.split("\\.",-1);
        if(parts.length!=4)return false;
        for(String part:parts){
            if(part.isEmpty()||part.length()>3||
                (part.length()>1&&part.charAt(0)=='0'))return false;
            int num=0;
            for(int i=0;i<part.length();i++){
                char c=part.charAt(i);
                if(c<'0'||c>'9')return false;
                num=num*10+(c-'0');
            }
            if(num>255)return false;
        }
        return true;
    }
    static boolean isDnsName(String value){
        if(value==null||value.length()<3||value.length()>253)return false;
        String[] labels=value.split("\\.",-1);
        if(labels.length<2)return false;
        boolean letters=false;
        for(String label:labels){
            if(label.isEmpty()||label.length()>63||label.charAt(0)=='-'||
                label.charAt(label.length()-1)=='-')return false;
            for(int i=0;i<label.length();i++){
                char c=label.charAt(i);
                boolean alpha=(c>='a'&&c<='z')||(c>='A'&&c<='Z');
                boolean digit=c>='0'&&c<='9';
                if(!alpha&&!digit&&c!='-')return false;
                if(alpha)letters=true;
            }
        }
        return letters;
    }
    static boolean isIPv6Literal(String value) {
        if (value == null || value.indexOf(':') < 0 || value.indexOf('%') >= 0 || value.contains(":::")) return false;
        String[] halves = value.split("::", -1);
        if (halves.length > 2) return false;
        int[] left = words(halves[0], halves.length == 1);
        int[] right = halves.length == 2 ? words(halves[1], true) : new int[0];
        if (left == null || right == null) return false;
        int num = left.length + right.length;
        if (halves.length == 1 ? num != 8 : num >= 8) return false;
        int[] ip = new int[8];
        System.arraycopy(left, 0, ip, 0, left.length);
        System.arraycopy(right, 0, ip, 8 - right.length, right.length);
        // M0 requires actual IPv4 or native IPv6, not an IPv4-mapped IPv6 alias.
        return !(ip[0] == 0 && ip[1] == 0 && ip[2] == 0 && ip[3] == 0 && ip[4] == 0 && ip[5] == 0xffff);
    }
    private static int[] words(String part, boolean allowLastIpv4) {
        if (part.isEmpty()) return new int[0];
        String[] tokens = part.split(":", -1);
        if (tokens.length > 8) return null;
        int[] out = new int[9];
        int used = 0;
        for (int i = 0; i < tokens.length; i++) {
            String t = tokens[i];
            if (t.indexOf('.') >= 0) {
                if (!allowLastIpv4 || i != tokens.length - 1 || !isIPv4Literal(t)) return null;
                String[] v4 = t.split("\\.");
                out[used++] = (Integer.parseInt(v4[0]) << 8) | Integer.parseInt(v4[1]);
                out[used++] = (Integer.parseInt(v4[2]) << 8) | Integer.parseInt(v4[3]);
            } else {
                if (t.isEmpty() || t.length() > 4) return null;
                int word = 0;
                for (int j = 0; j < t.length(); j++) {
                    char c = t.charAt(j);
                    int digit = c >= '0' && c <= '9' ? c - '0'
                        : c >= 'a' && c <= 'f' ? c - 'a' + 10
                        : c >= 'A' && c <= 'F' ? c - 'A' + 10 : -1;
                    if (digit < 0) return null;
                    word = (word << 4) | digit;
                }
                out[used++] = word;
            }
        }
        return java.util.Arrays.copyOf(out, used);
    }
    static boolean valid(String value) {
        return isIPv4Literal(value) || isIPv6Literal(value) || isDnsName(value);
    }
    static String canonical(String raw) {
        String s = raw == null ? "" : raw.trim();
        if (s.startsWith("[") && s.endsWith("]") && isIPv6Literal(s.substring(1, s.length() - 1))) {
            s = s.substring(1, s.length() - 1);
        }
        if (!valid(s)) throw new IllegalArgumentException("服务器地址须为裸 IPv4、IPv6 或域名");
        return s;
    }
}
