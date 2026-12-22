package org.monstalights.preview;

import java.security.GeneralSecurityException;
import java.util.Arrays;
import javax.crypto.KeyGenerator;

public class LoginRecordTest {
    public static void main(String[] args) throws Exception {
        KeyGenerator generator=KeyGenerator.getInstance("AES");
        generator.init(256);
        javax.crypto.SecretKey key=generator.generateKey();
        char[] sample="sample-🎨-試験".toCharArray();
        String field="pass.first";
        String saved=LoginRecord.seal(key,field,sample);
        if(saved.equals(LoginRecord.seal(key,field,sample)) ||
           !Arrays.equals(sample,LoginRecord.open(key,field,saved)))throw new AssertionError();
        for(String other:new String[]{"user.first","pass.second"}){
            try{LoginRecord.open(key,other,saved);throw new AssertionError();}
            catch(GeneralSecurityException expected){}
        }
        System.out.println("Login record round trip and field isolation passed");
    }
}
