package main

/*
#include <stdlib.h>
*/
import "C"
import "github.com/lly8666/wobuzhidao/internal/realityfront"

//export WBDH3443Run
func WBDH3443Run(fd C.int,name *C.char,n C.int,gate C.int,nonce *C.char,nonceLen C.int)*C.char{
 if name==nil||n<=0||n>15{return C.CString(`{"pass":false,"failure":"invalid name"}`)}
 return C.CString(realityfront.H3443RunCold(int(fd),C.GoStringN(name,n),gate!=0,C.GoStringN(nonce,nonceLen)))
}
func main(){}
