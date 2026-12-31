#define _GNU_SOURCE
#include <malloc.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <limits.h>
static char directory[PATH_MAX];
static void *sample(void *ignored) {
    unsigned last=0;
    char trigger[PATH_MAX], tmp[PATH_MAX], report[PATH_MAX];
    snprintf(trigger,sizeof(trigger),"%s/trigger",directory);
    for (;;) {
        usleep(200000);
        FILE *in=fopen(trigger,"r");
        unsigned n=0;
        if (!in) continue;
        int ok=fscanf(in,"%u",&n); fclose(in);
        if (ok!=1 || n==last || n==0) continue;
        snprintf(tmp,sizeof(tmp),"%s/%u.tmp",directory,n);
        snprintf(report,sizeof(report),"%s/%u.xml",directory,n);
        FILE *out=fopen(tmp,"w");
        if (!out) continue;
        int rc=malloc_info(0,out);
        if (fclose(out)==0 && rc==0 && rename(tmp,report)==0) last=n;
    }
    return NULL;
}
__attribute__((constructor)) static void init(void) {
    const char *s=getenv("H3363_MALLOC_REPORT_DIR");
    if (!s || !*s || strlen(s)>sizeof(directory)-64) return;
    strcpy(directory,s);
    pthread_t th; pthread_attr_t attr;
    if (pthread_attr_init(&attr)) return;
    pthread_attr_setstacksize(&attr,128*1024);
    pthread_attr_setdetachstate(&attr,PTHREAD_CREATE_DETACHED);
    pthread_create(&th,&attr,sample,NULL);
    pthread_attr_destroy(&attr);
}
