package org.wbdnext.android.outer;
import android.os.Parcel;
import android.os.ParcelFileDescriptor;
import android.os.Parcelable;
import java.io.IOException;

/** A single transfer duplicate, separate from the Shell control FD. */
public final class OuterCarrierLease implements Parcelable, AutoCloseable {
    public static final String VIRTUAL_7="VIRTUAL_7",ETHERNET_5="ETHERNET_5";
    public final String sessionId,interfaceName,kind,controlState;
    private ParcelFileDescriptor data;
    private boolean transferred;
    OuterCarrierLease(String id,String name,String kind,String state,ParcelFileDescriptor data){
        this.sessionId=id;this.interfaceName=name;this.kind=kind;this.controlState=state;this.data=data;
    }
    private OuterCarrierLease(Parcel in){
        sessionId=in.readString();interfaceName=in.readString();kind=in.readString();controlState=in.readString();
        data=in.readParcelable(ParcelFileDescriptor.class.getClassLoader());
    }
    public synchronized boolean hasData(){return data!=null&&data.getFileDescriptor().valid();}
    public synchronized int detachForNative(){
        if(!hasData())throw new IllegalStateException("no unconsumed carrier FD");
        int fd=data.detachFd();data=null;transferred=true;return fd;
    }
    public synchronized boolean wasDetached(){return transferred;}
    @Override public synchronized void close()throws IOException{
        if(data!=null){try{data.close();}finally{data=null;}}
    }
    @Override public synchronized int describeContents(){return data==null?0:CONTENTS_FILE_DESCRIPTOR;}
    @Override public synchronized void writeToParcel(Parcel dest,int flags){
        dest.writeString(sessionId);dest.writeString(interfaceName);dest.writeString(kind);dest.writeString(controlState);
        dest.writeParcelable(data,flags);
    }
    public static final Creator<OuterCarrierLease> CREATOR=new Creator<OuterCarrierLease>(){
        @Override public OuterCarrierLease createFromParcel(Parcel in){return new OuterCarrierLease(in);}
        @Override public OuterCarrierLease[] newArray(int size){return new OuterCarrierLease[size];}
    };
}
