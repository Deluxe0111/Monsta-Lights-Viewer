package org.monstalights.preview;

import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.util.Arrays;
import java.util.Base64;
import javax.crypto.Cipher;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

// Bind both fields to the same random row ID. Listing accounts never opens passwords.
final class LoginRecord {
    private static final String ALG="AES/GCM/NoPadding";
    private static final int IV=12;
    private static byte[] context(String field){
        return ("monsta-login-v1/"+field).getBytes(StandardCharsets.UTF_8);
    }
    static String seal(SecretKey key,String field,char[] text) throws GeneralSecurityException {
        Cipher c=Cipher.getInstance(ALG);
        c.init(Cipher.ENCRYPT_MODE,key);
        c.updateAAD(context(field));
        byte[] iv=c.getIV();
        if(iv.length!=IV)throw new GeneralSecurityException();
        ByteBuffer data=ByteBuffer.allocate(text.length*2);
        try {
            for(char ch:text)data.putChar(ch);
            byte[] encrypted=c.doFinal(data.array());
            return Base64.getEncoder().encodeToString(ByteBuffer.allocate(IV+encrypted.length)
                .put(iv).put(encrypted).array());
        }finally{Arrays.fill(data.array(),(byte)0);}
    }
    static char[] open(SecretKey key,String field,String value) throws GeneralSecurityException {
        byte[] raw=Base64.getDecoder().decode(value);
        if(raw.length<IV+18 || raw.length>8192 || raw.length%2!=0)throw new GeneralSecurityException();
        Cipher c=Cipher.getInstance(ALG);
        c.init(Cipher.DECRYPT_MODE,key,new GCMParameterSpec(128,raw,0,IV));
        c.updateAAD(context(field));
        byte[] bytes=c.doFinal(raw,IV,raw.length-IV);
        try {
            char[] result=new char[bytes.length/2];
            ByteBuffer.wrap(bytes).asCharBuffer().get(result);
            return result;
        }finally{Arrays.fill(bytes,(byte)0);}
    }
}
