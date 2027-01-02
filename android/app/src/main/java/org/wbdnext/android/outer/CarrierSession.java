package org.wbdnext.android.outer;
import android.os.ParcelFileDescriptor;
import org.json.JSONObject;
interface CarrierSession {
    void open() throws Exception;
    ParcelFileDescriptor duplicateForApp() throws Exception;
    String name();
    String kind();
    JSONObject status();
    JSONObject close();
}
