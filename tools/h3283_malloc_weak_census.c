/* H3283 A5: test-only allocator census, no malloc/free interposition, no trim. */
#define _GNU_SOURCE
#include <errno.h>
#include <malloc.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <sys/stat.h>
#include <fcntl.h>
static char directory[4096];
static void *sample(void *unused) {
    (void)unused;
    int trimmed=0;
    for (unsigned i=0;;i++) {
        struct timespec delay={5,0};
        while(nanosleep(&delay,&delay)==-1 && errno==EINTR) {}
        struct timespec t;
        if(clock_gettime(CLOCK_MONOTONIC,&t)!=0) continue;
        char filename[4352],pending[4352];
        int n=snprintf(filename,sizeof(filename),"%s/malloc-%ld-%09ld.%ld.xml",
            directory,(long)t.tv_sec,t.tv_nsec,(long)getpid());
        if(n<0 || (size_t)n>=sizeof(filename)-8) continue;
        snprintf(pending,sizeof(pending),"%s.tmp",filename);
        int fd=open(pending,O_WRONLY|O_CREAT|O_EXCL|O_CLOEXEC,0600);
        if(fd<0) continue;
        FILE *fp=fdopen(fd,"w");
        if(!fp) { close(fd); unlink(pending); continue; }
        int rc=malloc_info(0,fp);
        int close_rc=fclose(fp);
        if(rc==0 && close_rc==0) rename(pending,filename); else unlink(pending);
        /* Optional explicit post-retirement diagnostic; never called in base or load. */
        if(!trimmed) {
            char req[4352],report[4352],tmp[4352];
            snprintf(req,sizeof(req),"%s/trim-%ld.request",directory,(long)getpid());
            if(unlink(req)==0) {
                trimmed=1;
                struct timespec before,after;
                clock_gettime(CLOCK_MONOTONIC,&before);
                int rc=malloc_trim(0);
                clock_gettime(CLOCK_MONOTONIC,&after);
                snprintf(report,sizeof(report),"%s/trim-%ld.receipt",directory,(long)getpid());
                snprintf(tmp,sizeof(tmp),"%s/trim-%ld.receipt.tmp",directory,(long)getpid());
                FILE *f=fopen(tmp,"wx");
                if(f) {
                    fprintf(f,"{\"pid\":%ld,\"rc\":%d,\"before_ns\":%lld,\"after_ns\":%lld}\n",(long)getpid(),rc,(long long)before.tv_sec*1000000000LL+before.tv_nsec,(long long)after.tv_sec*1000000000LL+after.tv_nsec);
                    if(fclose(f)==0) rename(tmp,report);
                }
            }
        }
    }
    return NULL;
}
__attribute__((constructor)) static void start(void) {
    const char *d=getenv("H3283_MALLOC_INFO_DIR");
    if(!d || d[0]!='/' || strlen(d)>=sizeof(directory)) return;
    strcpy(directory,d);
    pthread_t th;
    if(pthread_create(&th,NULL,sample,NULL)==0) pthread_detach(th);
}
