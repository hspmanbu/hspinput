package app.qingjian.inputmethod.keyboard

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.view.MotionEvent
import android.view.View
import android.view.animation.DecelerateInterpolator
import app.qingjian.inputmethod.panel.base.PanelIcons
import app.qingjian.inputmethod.settings.BottomAction
import app.qingjian.inputmethod.theme.Palette
import kotlin.math.abs

/**
 * 全面屏适配的底栏：键盘下面 40dp，左右两个角各放一个键，也可以空着。
 * [inset] 是底栏再往下让给系统导航栏的高度，图标画在它上面的那一段里。
 *
 * 中部区域平时完全空白（对齐澎湃 OS 全面屏底栏风格）；按住中部左右滑动时触发光标逐字移动，
 * 并同步在中部浮现柔和的动态交互轨道与方向指示，松手后平滑淡出归隐。
 */
@SuppressLint("ViewConstructor")
class BottomActionsView(
    context: Context,
    private val palette: Palette,
    private var inset: Int,
    private val left: BottomAction,
    private val right: BottomAction,
    private val onAction: (BottomAction) -> Unit,
    private val onMoveCursor: (Int) -> Unit = {},
) : View(context) {
    private val density = resources.displayMetrics.density
    private val stripHeight = 40f * density
    private val slotWidth = 72f * density
    private val cursorStartSlop = 8f * density
    private val cursorStepPx = 12f * density

    private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = palette.gloss }
    private val trackPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = palette.gloss
        style = Paint.Style.FILL
    }
    private val thumbPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = palette.brand
        style = Paint.Style.FILL
    }
    private val chevronPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.8f * density
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private val chevronPath = Path()

    private var downX = 0f
    private var downY = 0f
    private var anchorX = 0f
    private var downInMiddle = false
    private var draggingCursor = false
    private var dragOffset = 0f
    private var lastDirection = 0

    private var trackAlpha = 0f
    private var fadeAnimator: ValueAnimator? = null

    init {
        setBackgroundColor(palette.board)
    }

    fun updateInset(newInset: Int) {
        val clamped = newInset.coerceAtLeast(0)
        if (inset == clamped) return
        inset = clamped
        requestLayout()
        invalidate()
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        setMeasuredDimension(MeasureSpec.getSize(widthMeasureSpec), (stripHeight + inset).toInt())
    }

    override fun onDraw(canvas: Canvas) {
        val cy = stripHeight / 2 + 2 * density
        left.icon?.let { PanelIcons.draw(canvas, it, slotWidth / 2, cy, 24 * density, stroke) }
        right.icon?.let { PanelIcons.draw(canvas, it, width - slotWidth / 2, cy, 24 * density, stroke) }

        if (trackAlpha > 0.01f) {
            drawCursorTrack(canvas, cy)
        }
    }

    private fun drawCursorTrack(canvas: Canvas, cy: Float) {
        val midWidth = (width - slotWidth * 2f - 40f * density).coerceAtLeast(0f)
        if (midWidth < 48f * density) return

        val trackW = minOf(midWidth, 128f * density)
        val trackH = 5f * density
        val trackRadius = trackH / 2f
        val cx = width / 2f
        val trackLeft = cx - trackW / 2f
        val trackRight = cx + trackW / 2f

        trackPaint.alpha = (56 * trackAlpha).toInt().coerceIn(0, 255)
        canvas.drawRoundRect(
            trackLeft,
            cy - trackRadius,
            trackRight,
            cy + trackRadius,
            trackRadius,
            trackRadius,
            trackPaint,
        )

        val thumbW = minOf(trackW * 0.36f, 40f * density)
        val maxShift = (trackW - thumbW) / 2f
        val thumbCx = cx + dragOffset * maxShift
        thumbPaint.alpha = (218 * trackAlpha).toInt().coerceIn(0, 255)
        canvas.drawRoundRect(
            thumbCx - thumbW / 2f,
            cy - trackRadius,
            thumbCx + thumbW / 2f,
            cy + trackRadius,
            trackRadius,
            trackRadius,
            thumbPaint,
        )

        val arrowGap = 11f * density
        val arrowSize = 3.8f * density
        drawChevron(canvas, trackLeft - arrowGap, cy, arrowSize, leftArrow = true, active = lastDirection < 0)
        drawChevron(canvas, trackRight + arrowGap, cy, arrowSize, leftArrow = false, active = lastDirection > 0)
    }

    private fun drawChevron(
        canvas: Canvas,
        cx: Float,
        cy: Float,
        size: Float,
        leftArrow: Boolean,
        active: Boolean,
    ) {
        chevronPaint.color = if (active) palette.brand else palette.gloss
        chevronPaint.alpha = ((if (active) 220 else 110) * trackAlpha).toInt().coerceIn(0, 255)
        val dir = if (leftArrow) 1f else -1f
        chevronPath.reset()
        chevronPath.moveTo(cx + dir * size * 0.5f, cy - size)
        chevronPath.lineTo(cx - dir * size * 0.5f, cy)
        chevronPath.lineTo(cx + dir * size * 0.5f, cy + size)
        canvas.drawPath(chevronPath, chevronPaint)
    }

    private fun animateTrackTo(targetAlpha: Float, durationMs: Long, resetOffset: Boolean) {
        fadeAnimator?.cancel()
        val startAlpha = trackAlpha
        val startOffset = dragOffset
        fadeAnimator = ValueAnimator.ofFloat(0f, 1f).apply {
            duration = durationMs
            interpolator = DecelerateInterpolator()
            addUpdateListener { anim ->
                val t = anim.animatedValue as Float
                trackAlpha = startAlpha + (targetAlpha - startAlpha) * t
                if (resetOffset) {
                    dragOffset = startOffset * (1f - t)
                }
                invalidate()
            }
            start()
        }
    }

    override fun onDetachedFromWindow() {
        fadeAnimator?.cancel()
        fadeAnimator = null
        super.onDetachedFromWindow()
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                downX = event.x
                downY = event.y
                anchorX = event.x
                downInMiddle = event.x >= slotWidth && event.x <= width - slotWidth
                draggingCursor = false
                if (downInMiddle) {
                    fadeAnimator?.cancel()
                }
            }
            MotionEvent.ACTION_MOVE -> {
                if (downInMiddle) {
                    val totalDx = event.x - downX
                    val totalDy = event.y - downY
                    if (!draggingCursor && abs(totalDx) >= cursorStartSlop && abs(totalDx) >= abs(totalDy)) {
                        draggingCursor = true
                        anchorX = event.x
                        lastDirection = if (totalDx > 0f) 1 else -1
                        Haptics.hold(context)
                        animateTrackTo(targetAlpha = 1f, durationMs = 90L, resetOffset = false)
                    }
                    if (draggingCursor) {
                        val travelScale = (width * 0.22f).coerceAtLeast(48f * density)
                        dragOffset = (totalDx / travelScale).coerceIn(-1f, 1f)
                        val steps = ((event.x - anchorX) / cursorStepPx).toInt()
                        if (steps != 0) {
                            anchorX += steps * cursorStepPx
                            lastDirection = if (steps > 0) 1 else -1
                            onMoveCursor(steps)
                            Haptics.tap(context)
                        }
                        invalidate()
                    }
                }
            }
            MotionEvent.ACTION_UP -> {
                if (draggingCursor) {
                    draggingCursor = false
                    downInMiddle = false
                    animateTrackTo(targetAlpha = 0f, durationMs = 160L, resetOffset = true)
                } else {
                    downInMiddle = false
                    when {
                        event.x < slotWidth -> onAction(left)
                        event.x > width - slotWidth -> onAction(right)
                    }
                }
            }
            MotionEvent.ACTION_CANCEL -> {
                if (draggingCursor) {
                    draggingCursor = false
                    animateTrackTo(targetAlpha = 0f, durationMs = 160L, resetOffset = true)
                }
                downInMiddle = false
            }
        }
        return true
    }
}
