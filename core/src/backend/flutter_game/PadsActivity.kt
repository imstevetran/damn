import android.hardware.input.InputManager
import android.os.Handler
import android.view.KeyEvent
import android.view.MotionEvent
import io.flutter.embedding.android.FlutterActivity
import org.flame_engine.gamepads_android.GamepadsCompatibleActivity

/// The app's window hands what a game controller does (its sticks, its
/// buttons) to the gamepads plugin, which reads nothing without it. Damn
/// writes this for apps that read controllers.
class MainActivity : FlutterActivity(), GamepadsCompatibleActivity {
    private var onKey: ((KeyEvent) -> Boolean)? = null
    private var onMotion: ((MotionEvent) -> Boolean)? = null

    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean =
        onMotion?.invoke(event) == true || super.dispatchGenericMotionEvent(event)

    override fun dispatchKeyEvent(event: KeyEvent): Boolean =
        onKey?.invoke(event) == true || super.dispatchKeyEvent(event)

    override fun registerInputDeviceListener(listener: InputManager.InputDeviceListener, handler: Handler?) {
        (getSystemService(INPUT_SERVICE) as InputManager).registerInputDeviceListener(listener, handler)
    }

    override fun registerKeyEventHandler(handler: (KeyEvent) -> Boolean) {
        onKey = handler
    }

    override fun registerMotionEventHandler(handler: (MotionEvent) -> Boolean) {
        onMotion = handler
    }
}
