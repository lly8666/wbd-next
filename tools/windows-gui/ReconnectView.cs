using System;
using System.Globalization;
using System.IO;
using System.Text.RegularExpressions;

namespace Wbd.Gui {
    // Native supervisor owns the retry budget. This class never starts a process.
    public static class ReconnectView {
        public const string Key="reconnect-max-attempts";
        public static int ParseLimit(object value) {
            int n;
            if (value==null || !Int32.TryParse(Convert.ToString(value,CultureInfo.InvariantCulture),
                NumberStyles.None,CultureInfo.InvariantCulture,out n) || n<0)
                throw new InvalidDataException("自动重连次数必须为非负整数（0 为不限次数）。");
            return n;
        }
        public static bool Retry(string line,out string caption) {
            caption=null;
            var m=Regex.Match(line??"",@"^WBD_RECONNECT_RETRY attempt=([0-9]+) limit=([0-9]+) delay_ms=([0-9]+)$");
            int n,limit; long delay;
            if (!m.Success || !Int32.TryParse(m.Groups[1].Value,out n) || !Int32.TryParse(m.Groups[2].Value,out limit) ||
                !Int64.TryParse(m.Groups[3].Value,out delay) || n<1 || (limit>0&&n>limit)) return false;
            caption="正在自动重连 · 第 "+n+" 次"+(limit==0?"（不限次数）":" / "+limit)+
                " · 等待 "+(delay/1000.0).ToString("0.###",CultureInfo.InvariantCulture)+" 秒";
            return true;
        }
        public static string Terminal(string line) {
            var exhausted=Regex.Match(line??"",@"^WBD_RECONNECT_EXHAUSTED limit=([0-9]+) attempts=([0-9]+)$");
            int cap,used;
            if(exhausted.Success&&Int32.TryParse(exhausted.Groups[1].Value,out cap)&&Int32.TryParse(exhausted.Groups[2].Value,out used)&&cap>0&&used==cap)
                return "自动重连次数已用完（"+used+" 次）";
            switch(line) {
                case "WBD_RECONNECT_TERMINAL reason=exhausted": return "自动重连次数已用完";
                case "WBD_RECONNECT_TERMINAL reason=auth": return "认证失败 · 请检查账号或密钥";
                case "WBD_RECONNECT_TERMINAL reason=config": return "配置无效 · 请检查设置";
                case "WBD_RECONNECT_TERMINAL reason=cleanup": return "连接结束 · 网络清理未完成";
                case "WBD_RECONNECT_TERMINAL reason=nonretryable": return "连接结束 · 不可自动重试";
                case "WBD_RECONNECT_TERMINAL reason=stopped": return "未连接";
                default: return null;
            }
        }
    }
}
