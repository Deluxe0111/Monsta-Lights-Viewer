package org.monstalights.preview;

import android.app.*;
import android.content.*;
import android.graphics.*;
import android.graphics.drawable.ColorDrawable;
import android.hardware.input.InputManager;
import android.os.*;
import android.text.*;
import android.view.*;
import android.widget.*;
import java.util.Arrays;
import java.util.UUID;

public final class ViewerActivity extends NativeActivity implements InputManager.InputDeviceListener {
    static { System.loadLibrary("monsta"); }
    private static native void input(int kind, int id, float x, float y, float z, float w);
    private static native void connect(String user, char[] secret, String code, String install, String version, boolean restore);
    private static native String status();
    private static native void logout();

    private final Handler main = new Handler(Looper.getMainLooper());
    private Dialog overlay;
    private AlertDialog form;
    private Button action, view;
    private boolean first;
    private TextView label;
    private int phase;
    private int controller = -1;
    private String last = "";
    private final Runnable refresh = new Runnable() {
        public void run() {
            String current = status();
            if (current != null && !current.equals(last)) {
                last = current;
                int sep = current.indexOf(':');
                phase = Integer.parseInt(current.substring(0,sep));
                String[] states = getResources().getStringArray(R.array.states);
                String detail = "";
                if (phase == 3) {
                    String live = current.substring(sep+1);
                    int end = live.lastIndexOf('\n');
                    if (end >= 0) {
                        String[] counts = live.substring(end+1).split("  ·  ");
                        detail = "  " + live.substring(0,end);
                        if (counts.length == 4) detail += "\n" + getString(R.string.stats,counts[0],counts[1],counts[2],counts[3]);
                    }
                }
                label.setText(states[phase] + detail);
                action.setText(phase == 3 ? R.string.logout : busy() ? android.R.string.cancel : R.string.login);
                action.setEnabled(phase != 4);
                view.setVisibility(phase == 3 ? View.VISIBLE : View.GONE);
                if (phase != 3) { first = false; view.setText(R.string.first); }
            }
            main.postDelayed(this, 300);
        }
    };

    private boolean busy() { return phase >= 1 && phase <= 4; }
    private static void reset() { input(4,0,0,0,0,0); }

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        // A separate window keeps Android controls above NativeActivity's Vulkan surface.
        overlay = new Dialog(this, android.R.style.Theme_Material_NoActionBar_Fullscreen) {
            @Override public boolean dispatchGenericMotionEvent(MotionEvent e) {
                if (e.isFromSource(InputDevice.SOURCE_JOYSTICK) && e.getActionMasked() == MotionEvent.ACTION_MOVE) {
                    controller = e.getDeviceId();
                    float rx = e.getAxisValue(MotionEvent.AXIS_Z);
                    float ry = e.getAxisValue(MotionEvent.AXIS_RZ);
                    float altX = e.getAxisValue(MotionEvent.AXIS_RX);
                    float altY = e.getAxisValue(MotionEvent.AXIS_RY);
                    if (altX*altX + altY*altY > rx*rx + ry*ry) { rx = altX; ry = altY; }
                    input(3,controller,e.getAxisValue(MotionEvent.AXIS_X),
                        e.getAxisValue(MotionEvent.AXIS_Y),rx,ry);
                    return true;
                }
                return super.dispatchGenericMotionEvent(e);
            }
            @Override public void onWindowFocusChanged(boolean focus) {
                super.onWindowFocusChanged(focus);
                if (!focus) reset();
            }
        };
        overlay.setOnCancelListener(d -> { logout(); finish(); });
        Window w = overlay.getWindow();
        w.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
        w.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
        FrameLayout layout = new FrameLayout(this);
        View world = new View(this);
        world.setOnTouchListener((v,e) -> {
            int a = e.getActionMasked();
            if (a == MotionEvent.ACTION_CANCEL) { reset(); return true; }
            int kind = a == MotionEvent.ACTION_MOVE ? 1 :
                (a == MotionEvent.ACTION_DOWN || a == MotionEvent.ACTION_POINTER_DOWN ? 0 : 2);
            float unit = Math.max(1,Math.min(v.getWidth(),v.getHeight()));
            for (int i=0;i<e.getPointerCount();i++) {
                if (kind != 1 && i != e.getActionIndex()) continue;
                input(kind,e.getPointerId(i),e.getX(i)/unit,e.getY(i)/unit,
                    e.getX(i)<v.getWidth()*0.5f ? 1 : 0,0);
            }
            return true;
        });
        layout.addView(world);
        LinearLayout bar = new LinearLayout(this);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setBackgroundColor(0xCE10162A);
        int pad = (int)(getResources().getDisplayMetrics().density*12);
        bar.setPadding(pad,0,pad,0);
        label = new TextView(this);
        label.setTextColor(Color.WHITE);
        label.setMaxLines(3);
        action = new Button(this);
        action.setOnClickListener(v -> { reset(); if (busy()) logout(); else showForm(); });
        bar.addView(label,new LinearLayout.LayoutParams(0,-2,1));
        view = new Button(this);
        view.setText(R.string.first);
        view.setOnClickListener(v -> {
            first = !first;
            input(5,first ? 1 : 0,0,0,0,0);
            view.setText(first ? R.string.third : R.string.first);
        });
        bar.addView(view);
        bar.addView(action);
        layout.addView(bar,new FrameLayout.LayoutParams(-1,-2,Gravity.TOP));
        layout.setOnApplyWindowInsetsListener((v,in) -> {
            v.setPadding(in.getSystemWindowInsetLeft(),in.getSystemWindowInsetTop(),
                in.getSystemWindowInsetRight(),in.getSystemWindowInsetBottom());
            return in;
        });
        overlay.setContentView(layout);
        overlay.show();
        w.setLayout(-1,-1);
    }

    private EditText field(int hint, int type, LinearLayout layout) {
        EditText f = new EditText(this);
        f.setSingleLine(true);
        f.setInputType(type);
        f.setHint(hint);
        f.setSaveEnabled(false);
        f.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);
        f.setImeOptions(android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        layout.addView(f);
        return f;
    }

    private void showForm() {
        if (form != null && form.isShowing()) return;
        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        int p = (int)(20*getResources().getDisplayMetrics().density);
        body.setPadding(p,0,p,0);
        TextView warning = new TextView(this);
        warning.setText(R.string.warning);
        body.addView(warning);
        android.widget.CheckBox restore = new android.widget.CheckBox(this);
        restore.setText(R.string.restore);
        restore.setSaveEnabled(false);
        body.addView(restore);
        EditText name = field(R.string.username,InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS,body);
        EditText pass = field(R.string.password,InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_PASSWORD,body);
        EditText code = field(R.string.mfa,InputType.TYPE_CLASS_NUMBER|InputType.TYPE_NUMBER_VARIATION_PASSWORD,body);
        ScrollView scroll = new ScrollView(this);
        scroll.addView(body);
        form = new AlertDialog.Builder(this).setTitle(R.string.title).setView(scroll)
            .setNegativeButton(android.R.string.cancel,null).setPositiveButton(R.string.login,null).create();
        form.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        form.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        form.setOnDismissListener(d -> { name.getText().clear(); pass.getText().clear(); code.getText().clear(); });
        form.show();
        form.getButton(DialogInterface.BUTTON_POSITIVE).setOnClickListener(v -> {
            String user = name.getText().toString().trim();
            if (user.isEmpty() || pass.length()==0) { (user.isEmpty()?name:pass).requestFocus(); return; }
            SharedPreferences prefs = getPreferences(MODE_PRIVATE);
            String install = prefs.getString("installation",null);
            if (install == null) {
                install = UUID.randomUUID().toString();
                prefs.edit().putString("installation",install).apply();
            }
            char[] secret = new char[pass.length()];
            pass.getText().getChars(0,secret.length,secret,0);
            try { connect(user,secret,code.getText().toString(),install,Build.VERSION.RELEASE,restore.isChecked()); }
            finally { Arrays.fill(secret,'\0'); form.dismiss(); }
            last = "";
            main.removeCallbacks(refresh);
            refresh.run();
        });
    }

    @Override protected void onResume() {
        super.onResume();
        getSystemService(InputManager.class).registerInputDeviceListener(this,main);
        main.removeCallbacks(refresh);
        refresh.run();
    }
    @Override protected void onPause() {
        reset();
        main.removeCallbacks(refresh);
        getSystemService(InputManager.class).unregisterInputDeviceListener(this);
        super.onPause();
    }
    @Override protected void onStop() { logout(); super.onStop(); }
    @Override protected void onDestroy() {
        if (form != null) form.dismiss();
        if (overlay != null) overlay.dismiss();
        super.onDestroy();
    }
    public void onInputDeviceRemoved(int id) { if (id == controller) reset(); }
    public void onInputDeviceChanged(int id) { if (id == controller) reset(); }
    public void onInputDeviceAdded(int id) {}
}
