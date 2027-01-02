#include <jni.h>
#include <linux/if.h>
#include <linux/if_tun.h>
#include <sys/ioctl.h>
#include <fcntl.h>
#include <errno.h>
#include <stdio.h>
#include <string.h>

JNIEXPORT jstring JNICALL Java_org_wbdnext_rootlessprobe_FdNative_inspect(JNIEnv *env, jclass clazz, jint fd) {
    (void)clazz;
    struct ifreq req;
    memset(&req, 0, sizeof(req));
    errno = 0;
    int ir = ioctl(fd, TUNGETIFF, &req);
    int ie = errno;
    char name[IFNAMSIZ]; memset(name, 0, sizeof(name));
    if (ir == 0) {
        memcpy(name, req.ifr_name, IFNAMSIZ-1);
        for (size_t i=0;i<IFNAMSIZ-1&&name[i];i++)
            if (!((name[i]>='a'&&name[i]<='z') || (name[i]>='A'&&name[i]<='Z') ||
                  (name[i]>='0'&&name[i]<='9') || name[i]=='_' || name[i]=='-')) name[i]='?';
    }
    errno=0; int old=fcntl(fd,F_GETFL); int olderr=errno;
    int set=-1, seterr=0, current=-1, currerr=0, restore=-1, restoreerr=0, restored=-1;
    if(old>=0){
        errno=0;set=fcntl(fd,F_SETFL,old|O_NONBLOCK);seterr=errno;
        errno=0;current=fcntl(fd,F_GETFL);currerr=errno;
        if(set==0){
            errno=0;restore=fcntl(fd,F_SETFL,old);restoreerr=errno;
            restored=fcntl(fd,F_GETFL);
        }
    }
    char buf[1024];
    snprintf(buf,sizeof(buf),"{\"ifreq_size\":%zu,\"ioctl_rc\":%d,\"ioctl_errno\":%d,\"ifname\":\"%s\",\"iff_flags\":%u,\"tap\":%s,\"no_pi\":%s,\"initial_getfl\":%d,\"initial_errno\":%d,\"set_nonblock_rc\":%d,\"set_nonblock_errno\":%d,\"after_getfl\":%d,\"after_errno\":%d,\"nonblock_readback\":%s,\"restore_rc\":%d,\"restore_errno\":%d,\"restored_getfl\":%d,\"flags_restored\":%s}",
        sizeof(req),ir,ie,name,ir==0?(unsigned short)req.ifr_flags:0,ir==0&&(req.ifr_flags&IFF_TAP)?"true":"false",ir==0&&(req.ifr_flags&IFF_NO_PI)?"true":"false",
        old,olderr,set,seterr,current,currerr,current>=0&&(current&O_NONBLOCK)?"true":"false",restore,restoreerr,restored,restored>=0&&restored==old?"true":"false");
    return (*env)->NewStringUTF(env,buf);
}
