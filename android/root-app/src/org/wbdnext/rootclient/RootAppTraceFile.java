package org.wbdnext.rootclient;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileNotFoundException;
import java.util.List;

/** Read-only, explicit URI grants for one completed trace ZIP. */
public final class RootAppTraceFile extends ContentProvider {
    static Uri uri(Context ctx,File file){
        return new Uri.Builder().scheme("content").authority(ctx.getPackageName()+".apptrace")
            .appendPath("zip").appendPath(file.getName()).build();
    }
    @Override public boolean onCreate(){return true;}
    private File file(Uri uri)throws FileNotFoundException{
        Context c=getContext();
        List<String> p=uri.getPathSegments();
        if(c==null||!uri.getAuthority().equals(c.getPackageName()+".apptrace")||
            p.size()!=2||!"zip".equals(p.get(0))||!p.get(1).matches("wbd-apptrace-[0-9]{13}\\.zip"))
            throw new FileNotFoundException();
        File f=new File(RootAppTrace.directory(c),p.get(1));
        if(!f.isFile())throw new FileNotFoundException();
        return f;
    }
    @Override public ParcelFileDescriptor openFile(Uri uri,String mode)throws FileNotFoundException{
        if(!"r".equals(mode))throw new FileNotFoundException();
        return ParcelFileDescriptor.open(file(uri),ParcelFileDescriptor.MODE_READ_ONLY);
    }
    @Override public String getType(Uri uri){return "application/zip";}
    @Override public Cursor query(Uri uri,String[] projection,String sel,String[] args,String sort){
        try{
            File f=file(uri);
            String[] cols=projection==null?new String[]{OpenableColumns.DISPLAY_NAME,OpenableColumns.SIZE}:projection;
            MatrixCursor cursor=new MatrixCursor(cols);
            Object[] values=new Object[cols.length];
            for(int i=0;i<cols.length;i++){
                if(OpenableColumns.DISPLAY_NAME.equals(cols[i]))values[i]=f.getName();
                if(OpenableColumns.SIZE.equals(cols[i]))values[i]=f.length();
            }
            cursor.addRow(values);return cursor;
        }catch(FileNotFoundException invalid){return null;}
    }
    @Override public Uri insert(Uri uri,ContentValues values){throw new UnsupportedOperationException();}
    @Override public int delete(Uri uri,String selection,String[] args){throw new UnsupportedOperationException();}
    @Override public int update(Uri uri,ContentValues values,String selection,String[] args){throw new UnsupportedOperationException();}
}

