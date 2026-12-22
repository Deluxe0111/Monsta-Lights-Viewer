package org.monstalights.preview;

import android.content.Context;
import android.content.SharedPreferences;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import java.security.KeyStore;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.UUID;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;

final class Accounts {
    private static final String ALIAS="monsta.accounts.v1";
    private final SharedPreferences prefs;
    private Pending pending;
    static final class Row {
        final String id,name;
        Row(String id,String name){this.id=id;this.name=name;}
    }
    private static final class Pending {
        final String id,user,password;
        Pending(String id,String user,String password){this.id=id;this.user=user;this.password=password;}
    }
    Accounts(Context context){prefs=context.getSharedPreferences(ALIAS,Context.MODE_PRIVATE);}
    private SecretKey key(boolean create) throws Exception {
        KeyStore store=KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        if(store.containsAlias(ALIAS))return (SecretKey)store.getKey(ALIAS,null);
        if(!create)throw new java.security.KeyStoreException();
        KeyGenerator generator=KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES,"AndroidKeyStore");
        generator.init(new KeyGenParameterSpec.Builder(ALIAS,KeyProperties.PURPOSE_ENCRYPT|KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256).build());
        return generator.generateKey();
    }
    ArrayList<Row> list(){
        ArrayList<Row> rows=new ArrayList<>();
        SecretKey k=null;
        for(String id:prefs.getAll().keySet()){
            if(!id.startsWith("user."))continue;
            String name=null;
            try{
                if(k==null)k=key(false);
                char[] chars=LoginRecord.open(k,id,prefs.getString(id,""));
                name=new String(chars);
                Arrays.fill(chars,'\0');
            }catch(Exception unavailable){ /* Allow removal of inaccessible rows. */ }
            rows.add(new Row(id.substring(5),name));
        }
        rows.sort((a,b)->String.valueOf(a.name).compareToIgnoreCase(String.valueOf(b.name)));
        return rows;
    }
    char[] password(Row row) throws Exception {
        String field="pass."+row.id;
        return LoginRecord.open(key(false),field,prefs.getString(field,""));
    }
    boolean stage(String user,char[] password){
        pending=null;
        try{
            String id=UUID.randomUUID().toString();
            for(Row row:list())if(user.equalsIgnoreCase(row.name)){id=row.id;break;}
            SecretKey k=key(true);
            pending=new Pending(id,LoginRecord.seal(k,"user."+id,user.toCharArray()),
                LoginRecord.seal(k,"pass."+id,password));
            return true;
        }catch(Exception unavailable){return false;}
    }
    void discard(){pending=null;}
    boolean finish(int phase){
        if(pending==null || phase==1 || phase==2)return true;
        Pending save=pending;
        pending=null;
        if(phase!=3)return true;
        return prefs.edit().putString("user."+save.id,save.user).putString("pass."+save.id,save.password).commit();
    }
    void forget(Row row){
        discard();
        prefs.edit().remove("user."+row.id).remove("pass."+row.id).apply();
    }
}
