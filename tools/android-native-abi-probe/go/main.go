package main

/*
#include <stdint.h>
#include <poll.h>
#include <errno.h>
#include <stddef.h>
uint32_t native_probe_rust_transform(uint8_t *buf, size_t n);
uint32_t native_probe_rust_uid(void);

static inline int wait_owned_pipe(int input, int cancel) {
  struct pollfd fds[2]={{input,POLLIN,0},{cancel,POLLIN,0}};
  int rc;
  do { rc=poll(fds,2,-1); } while(rc<0 && errno==EINTR);
  if(rc<0) return -1;
  if(fds[1].revents) return 2;
  if(fds[0].revents & POLLIN) return 1;
  return -1;
}
*/
import "C"
import (
  "sync"
  "syscall"
  "unsafe"
)

type session struct {
  cancel int
  done chan int
}
var mu sync.Mutex
var current *session

func writeAll(fd int, data []byte) error {
  for len(data)>0 {
    n,err:=syscall.Write(fd,data)
    if err==syscall.EINTR {continue}
    if err!=nil {return err}
    if n<=0 {return syscall.EIO}
    data=data[n:]
  }
  return nil
}

//export NativeProbeStart
func NativeProbeStart(inFD,outFD C.int) C.int {
  mu.Lock()
  defer mu.Unlock()
  if current!=nil {return -1}
  in,err:=syscall.Dup(int(inFD))
  if err!=nil{return -2}
  out,err:=syscall.Dup(int(outFD))
  if err!=nil{syscall.Close(in);return -3}
  cancel:=[]int{0,0}
  if err=syscall.Pipe(cancel);err!=nil{syscall.Close(in);syscall.Close(out);return -4}
  syscall.CloseOnExec(in); syscall.CloseOnExec(out); syscall.CloseOnExec(cancel[0]); syscall.CloseOnExec(cancel[1])
  s:=&session{cancel:cancel[1],done:make(chan int,1)}
  current=s
  go func(){
    total:=0
    defer func(){
      syscall.Close(in);syscall.Close(out);syscall.Close(cancel[0])
      s.done<-total
    }()
    data:=make([]byte,64)
    for {
      next:=C.wait_owned_pipe(C.int(in),C.int(cancel[0]))
      if next==2 {return}
      if next!=1 {total=-5;return}
      n,e:=syscall.Read(in,data)
      if e==syscall.EINTR {continue}
      if e!=nil||n<=0 {total=-6;return}
      // Rust mutates the borrowed scratch slice only during this call.
      value:=C.native_probe_rust_transform((*C.uint8_t)(unsafe.Pointer(&data[0])),C.size_t(n))
      if int(value)!=n {total=-7;return}
      if e=writeAll(out,data[:n]);e!=nil {total=-8;return}
      total+=n
    }
  }()
  return 0
}

//export NativeProbeStop
func NativeProbeStop() C.int {
  mu.Lock()
  defer mu.Unlock()
  s:=current
  if s==nil{return -9}
  current=nil
  _=writeAll(s.cancel,[]byte{1})
  result:=<-s.done
  syscall.Close(s.cancel)
  return C.int(result)
}

//export NativeProbeGoUID
func NativeProbeGoUID() C.int {return C.int(syscall.Getuid())}

//export NativeProbeRustUID
func NativeProbeRustUID() C.int {return C.int(C.native_probe_rust_uid())}

func main(){}
