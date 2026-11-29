package io.github.silvercrocus.nextep

import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
  }

  // An edge-to-edge window doesn't resize for the keyboard, and this WebView
  // doesn't tell the page how tall the keyboard is, so a field low on the
  // screen (the new-list field in "Add to list", say) ends up behind it.
  // Shrink the WebView by the keyboard's height instead; the page then lays
  // out above the keyboard. The listener sits on the WebView's parent: the
  // WebView has its own, which turns the insets into the page's safe-area
  // padding, and it still receives them.
  override fun onWebViewCreate(webView: WebView) {
    // Android draws the page's own scrollbar (a grey bar at the right edge
    // while scrolling); the CSS can't hide that one.
    webView.isVerticalScrollBarEnabled = false
    webView.isHorizontalScrollBarEnabled = false

    // The WebView only gets its parent once it's set as the content view.
    webView.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
      override fun onViewAttachedToWindow(v: View) {
        val parent = webView.parent as? ViewGroup ?: return
        ViewCompat.setOnApplyWindowInsetsListener(parent) { view, insets ->
          val keyboard = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
          (webView.layoutParams as? ViewGroup.MarginLayoutParams)?.let { params ->
            if (params.bottomMargin != keyboard) {
              params.bottomMargin = keyboard
              webView.layoutParams = params
            }
          }
          ViewCompat.onApplyWindowInsets(view, insets)
        }
        ViewCompat.requestApplyInsets(parent)
      }

      override fun onViewDetachedFromWindow(v: View) {}
    })
  }
}
