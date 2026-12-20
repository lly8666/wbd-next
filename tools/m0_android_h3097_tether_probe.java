package org.wbdnext.rootclient;

import android.app.Activity;
import android.app.Instrumentation;
import android.os.Bundle;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;

/** Test only: use the product's actual watcher through normal app permissions. */
public final class m0_android_h3097_tether_probe extends Instrumentation {
    @Override public void onCreate(Bundle args){super.onCreate(args);start();}
    @Override public void onStart(){
        final Bundle receipt=new Bundle();
        final AtomicReference<RootTetherScope> handle=new AtomicReference<>();
        final AtomicReference<Exception> failure=new AtomicReference<>();
        final CountDownLatch delivered=new CountDownLatch(1);
        final AtomicInteger result=new AtomicInteger(-1);
        int outcome=Activity.RESULT_CANCELED;
        try {
            runOnMainSync(()->{
                try{
                    handle.set(RootTetherScope.watch(getTargetContext(),(scopes,hardware,names)->{
                        if(hardware>=0){result.set(hardware);delivered.countDown();}
                    }));
                }catch(Exception e){failure.set(e);delivered.countDown();}
            });
            if(!delivered.await(6,TimeUnit.SECONDS))throw new IllegalStateException("offload callback absent");
            if(failure.get()!=null)throw failure.get();
            if(result.get()!=0&&result.get()!=2)throw new IllegalStateException("stock lab HAL not idle");
            int uid=android.os.Process.myUid();
            if(uid<10000)throw new IllegalStateException("root/system test process is not an app");
            receipt.putInt("hardware_status",result.get());
            receipt.putInt("application_uid",uid);
            receipt.putString("result","PASS");
            outcome=Activity.RESULT_OK;
        }catch(Exception e){
            receipt.putString("result","ERROR");
            receipt.putString("error",e.getClass().getSimpleName()+": "+e.getMessage());
        }finally{
            runOnMainSync(()->{RootTetherScope p=handle.get();if(p!=null)p.close();});
        }
        finish(outcome,receipt);
    }
}
