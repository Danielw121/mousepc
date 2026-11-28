package com.mousepc.app.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.animateOffsetAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardReturn
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Backspace
import androidx.compose.material.icons.filled.Circle
import androidx.compose.material.icons.filled.FastForward
import androidx.compose.material.icons.filled.FastRewind
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.Input
import androidx.compose.material.icons.filled.Keyboard
import androidx.compose.material.icons.filled.KeyboardHide
import androidx.compose.material.icons.filled.LinkOff
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.PowerSettingsNew
import androidx.compose.material.icons.filled.Remove
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import com.mousepc.app.AppSettings
import com.mousepc.app.Feedback
import com.mousepc.app.MousePcApp
import com.mousepc.app.SavedDevice
import com.mousepc.app.tv.AndroidTvRemote
import com.mousepc.app.tv.TvKey
import com.mousepc.app.tv.TvState
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.roundToInt

private val TvAccent = Color(0xFFB69CFF)
private val PowerRed = Color(0xFFFF5A5F)

/** Accesos directos: se abren con el enlace de cada app (la TV elige la app instalada). */
private val TV_APPS = listOf(
    Triple("YouTube", "https://www.youtube.com", Color(0xFFE5002D)),
    Triple("Netflix", "https://www.netflix.com/title", Color(0xFFB20710)),
    Triple("Prime Video", "https://app.primevideo.com", Color(0xFF0F79AF)),
    Triple("Disney+", "https://www.disneyplus.com", Color(0xFF1A3D9E)),
    Triple("Max", "https://play.max.com", Color(0xFF3A2BD6)),
    Triple("Spotify", "spotify://", Color(0xFF169C46)),
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TvRemoteScreen(tv: AndroidTvRemote, s: AppSettings) {
    val fb = (LocalContext.current.applicationContext as MousePcApp).feedback
    val view = LocalView.current
    var keyboard by remember { mutableStateOf(false) }
    var text by remember { mutableStateOf("") }
    val cs = MaterialTheme.colorScheme

    DisposableEffect(Unit) {
        view.keepScreenOn = true
        onDispose { view.keepScreenOn = false }
    }

    val connected = tv.state == TvState.CONNECTED
    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    DeviceSwitcher(
                        if (connected) tv.tvName else "Reconectando…",
                        connected = connected,
                        current = SavedDevice("tv", tv.lastHost, tv.tvName),
                    )
                },
                actions = {
                    IconButton(onClick = { keyboard = !keyboard; text = "" }) {
                        Icon(if (keyboard) Icons.Default.KeyboardHide else Icons.Default.Keyboard, "Escribir en la TV")
                    }
                    IconButton(onClick = { tv.disconnect() }) { Icon(Icons.Default.LinkOff, "Desconectar") }
                },
            )
        },
    ) { pad ->
        Column(
            Modifier
                .padding(pad)
                .fillMaxSize()
                .imePadding()
                .navigationBarsPadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            AnimatedVisibility(keyboard, enter = fadeIn() + expandVertically(), exit = fadeOut() + shrinkVertically()) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        value = text,
                        onValueChange = { text = it; tv.setText(it) },
                        placeholder = { Text("Escribe y aparece en la TV") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                        keyboardActions = KeyboardActions(onSearch = { tv.key(TvKey.ENTER); fb.tap(view) }),
                        modifier = Modifier.weight(1f),
                    )
                    TvButton(Icons.Default.Backspace, "Borrar", fb, repeat = true) {
                        // Con texto escrito aquí se reenvía el campo; si está vacío, borra en la TV.
                        if (text.isNotEmpty()) {
                            text = text.dropLast(1); tv.setText(text)
                        } else {
                            tv.key(TvKey.DEL)
                        }
                    }
                    TvButton(Icons.AutoMirrored.Filled.KeyboardReturn, "Enter", fb) { tv.key(TvKey.ENTER) }
                }
            }

            // Encendido, entrada y ajustes
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                TvButton(Icons.Default.PowerSettingsNew, "Encender / apagar", fb, tint = PowerRed) { tv.key(TvKey.POWER) }
                Spacer(Modifier.weight(1f))
                TvButton(Icons.Default.Input, "Entrada (HDMI)", fb) { tv.key(TvKey.TV_INPUT) }
                Spacer(Modifier.width(12.dp))
                TvButton(Icons.Default.Settings, "Ajustes de la TV", fb) { tv.key(TvKey.SETTINGS) }
            }

            // Joystick: mueve por la interfaz; tocar el centro = OK
            BoxWithConstraints(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                val size = minOf(maxWidth * 0.86f, 300.dp)
                Joystick(tv, fb, size)
            }

            // Atrás, inicio, silencio
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceEvenly) {
                LabeledTvButton(Icons.AutoMirrored.Filled.ArrowBack, "Atrás", fb) { tv.key(TvKey.BACK) }
                LabeledTvButton(Icons.Default.Home, "Inicio", fb, primary = true) { tv.key(TvKey.HOME) }
                LabeledTvButton(Icons.AutoMirrored.Filled.VolumeOff, "Silencio", fb) { tv.key(TvKey.MUTE) }
            }

            // Volumen y canal
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                val vol = tv.volume
                val volLabel = when {
                    vol == null || vol.second <= 0 -> "VOL" // algunas TVs (audio por barra de sonido) no informan el nivel
                    vol.third -> "MUDO"
                    else -> "VOL ${vol.first}"
                }
                Rocker(volLabel, fb, Modifier.weight(1f), { tv.key(TvKey.VOLUME_DOWN) }, { tv.key(TvKey.VOLUME_UP) })
                Rocker("CANAL", fb, Modifier.weight(1f), { tv.key(TvKey.CHANNEL_DOWN) }, { tv.key(TvKey.CHANNEL_UP) })
            }

            // Reproducción
            Row(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(28.dp))
                    .background(Brush.verticalGradient(listOf(cs.surfaceContainerHigh, cs.surfaceContainer)))
                    .border(1.dp, Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.10f), Color.Transparent)), RoundedCornerShape(28.dp))
                    .padding(vertical = 10.dp),
                horizontalArrangement = Arrangement.SpaceEvenly,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                TvButton(Icons.Default.SkipPrevious, "Anterior", fb) { tv.key(TvKey.MEDIA_PREVIOUS) }
                TvButton(Icons.Default.FastRewind, "Retroceder", fb, repeat = true) { tv.key(TvKey.MEDIA_REWIND) }
                TvButton(Icons.Default.PlayArrow, "Reproducir / pausar", fb, primary = true, size = 54) { tv.key(TvKey.MEDIA_PLAY_PAUSE) }
                TvButton(Icons.Default.FastForward, "Adelantar", fb, repeat = true) { tv.key(TvKey.MEDIA_FAST_FORWARD) }
                TvButton(Icons.Default.SkipNext, "Siguiente", fb) { tv.key(TvKey.MEDIA_NEXT) }
            }

            // Apps: dos filas de tres
            Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    "Apps",
                    style = MaterialTheme.typography.labelLarge,
                    fontWeight = FontWeight.Bold,
                    color = cs.onSurfaceVariant,
                    modifier = Modifier.padding(start = 4.dp),
                )
                TV_APPS.chunked(3).forEach { row ->
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        row.forEach { (label, link, color) ->
                            AppTile(label, color, fb, Modifier.weight(1f)) { tv.openApp(link) }
                        }
                    }
                }
            }
            Spacer(Modifier.height(4.dp))
        }
    }
}

private fun dirOf(v: Offset): Int =
    if (abs(v.x) > abs(v.y)) (if (v.x > 0) TvKey.DPAD_RIGHT else TvKey.DPAD_LEFT)
    else (if (v.y > 0) TvKey.DPAD_DOWN else TvKey.DPAD_UP)

/**
 * Joystick circular. Arrastrar la perilla mueve la selección de la TV y repite mientras se mantiene:
 * cuanto más lejos del centro, más rápido. Tocar el anillo apunta en esa dirección. Tocar el centro = OK.
 */
@Composable
private fun Joystick(tv: AndroidTvRemote, fb: Feedback, size: Dp) {
    val view = LocalView.current
    val cs = MaterialTheme.colorScheme
    var knob by remember { mutableStateOf(Offset.Zero) }
    var dragging by remember { mutableStateOf(false) }
    var activeDir by remember { mutableIntStateOf(0) }
    var pressedCenter by remember { mutableStateOf(false) }
    val shown by animateOffsetAsState(
        knob,
        if (dragging) spring(stiffness = 4000f) else spring(dampingRatio = 0.45f, stiffness = 500f),
        label = "knob",
    )
    val knobScale by animateFloatAsState(if (pressedCenter) 0.9f else 1f, spring(dampingRatio = 0.5f), label = "knobScale")
    val currentTv by rememberUpdatedState(tv)

    Box(
        Modifier
            .size(size)
            .pointerInput(Unit) {
                val radius = this.size.width / 2f
                val knobR = radius * 0.54f
                val maxTravel = radius - knobR - 8.dp.toPx()
                val slop = 10.dp.toPx()
                val center = Offset(radius, radius)
                coroutineScope {
                    awaitEachGesture {
                        val down = awaitFirstDown()
                        down.consume()
                        val onKnob = (down.position - center).getDistance() <= knobR * 1.1f
                        var dir = 0
                        var strength = 0f
                        var job: Job? = null
                        var moved = false

                        fun setDir(newDir: Int, str: Float) {
                            strength = str
                            if (newDir == dir) return
                            dir = newDir
                            activeDir = newDir
                            job?.cancel()
                            if (newDir == 0) return
                            currentTv.key(newDir)
                            fb.tap(view)
                            job = launch {
                                delay(380)
                                while (isActive) {
                                    currentTv.key(dir)
                                    fb.tick(view)
                                    delay((300 - 205 * strength).toLong()) // 300 ms suave … 95 ms al borde
                                }
                            }
                        }

                        if (onKnob) {
                            pressedCenter = true
                            dragging = true
                        } else {
                            setDir(dirOf(down.position - center), 0.35f)
                        }
                        while (true) {
                            val ev = awaitPointerEvent()
                            val ch = ev.changes.firstOrNull { it.id == down.id } ?: break
                            if (!ch.pressed) break
                            ch.consume()
                            if (onKnob) {
                                val delta = ch.position - down.position
                                val d = delta.getDistance()
                                if (d > slop) {
                                    moved = true
                                    pressedCenter = false
                                }
                                knob = if (d > maxTravel) delta * (maxTravel / d) else delta
                                val str = (minOf(d, maxTravel) / maxTravel)
                                if (str > 0.35f) setDir(dirOf(delta), (str - 0.35f) / 0.65f) else setDir(0, 0f)
                            } else {
                                setDir(dirOf(ch.position - center), 0.35f)
                            }
                        }
                        job?.cancel()
                        if (onKnob && !moved) {
                            currentTv.key(TvKey.DPAD_CENTER)
                            fb.select(view)
                        }
                        activeDir = 0
                        pressedCenter = false
                        dragging = false
                        knob = Offset.Zero
                    }
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        // Base con flechas
        Canvas(Modifier.fillMaxSize()) {
            val r = this.size.minDimension / 2
            drawCircle(
                Brush.radialGradient(listOf(cs.surfaceContainerHighest, cs.surfaceContainerHigh, cs.surfaceContainer), center, r),
                r,
            )
            drawCircle(Color.White.copy(alpha = 0.08f), r - 1.dp.toPx(), style = Stroke(2.dp.toPx()))
            drawCircle(Color.Black.copy(alpha = 0.18f), r * 0.62f, style = Stroke(1.dp.toPx()))
            val arrows = listOf(TvKey.DPAD_UP to 0f, TvKey.DPAD_RIGHT to 90f, TvKey.DPAD_DOWN to 180f, TvKey.DPAD_LEFT to 270f)
            for ((key, angle) in arrows) {
                rotate(angle) {
                    val active = activeDir == key
                    val y = center.y - r * 0.82f
                    val w = r * 0.11f
                    if (active) drawCircle(cs.primary.copy(alpha = 0.22f), r * 0.17f, Offset(center.x, y + w * 0.3f))
                    val p = Path().apply {
                        moveTo(center.x - w, y + w * 0.65f)
                        lineTo(center.x, y - w * 0.35f)
                        lineTo(center.x + w, y + w * 0.65f)
                    }
                    drawPath(
                        p, if (active) cs.primary else cs.onSurfaceVariant.copy(alpha = 0.8f),
                        style = Stroke(r * 0.045f, cap = StrokeCap.Round, join = StrokeJoin.Round),
                    )
                }
            }
        }
        // Perilla (OK): diámetro = 54 % del joystick (el mismo radio que usa el gesto)
        Box(
            Modifier
                .offset { IntOffset(shown.x.roundToInt(), shown.y.roundToInt()) }
                .size(size * 0.54f)
                .graphicsLayer { scaleX = knobScale; scaleY = knobScale }
                .shadow(14.dp, CircleShape)
                .clip(CircleShape)
                .background(Brush.linearGradient(listOf(cs.primary, TvAccent)))
                .border(2.dp, Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.45f), Color.Transparent)), CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Text("OK", color = cs.onPrimary, fontWeight = FontWeight.Bold, style = MaterialTheme.typography.titleLarge)
        }
    }
}

/** Botón redondo del control, con relieve suave. [repeat]: mantener apretado repite. */
@Composable
private fun TvButton(
    icon: ImageVector,
    description: String,
    fb: Feedback,
    size: Int = 48,
    primary: Boolean = false,
    repeat: Boolean = false,
    tint: Color? = null,
    action: () -> Unit,
) {
    val view = LocalView.current
    val cs = MaterialTheme.colorScheme
    val current by rememberUpdatedState(action)
    var pressed by remember { mutableStateOf(false) }
    val scale by animateFloatAsState(if (pressed) 0.88f else 1f, spring(dampingRatio = 0.5f, stiffness = 900f), label = "tvBtn")
    val fill = when {
        pressed -> listOf(cs.primary, TvAccent)
        primary -> listOf(Color(0xFF3B63C4), Color(0xFF223F8F))
        else -> listOf(Color(0xFF34353D), Color(0xFF22232A))
    }
    Box(
        Modifier
            .size(size.dp)
            .graphicsLayer { scaleX = scale; scaleY = scale }
            .shadow(if (pressed) 2.dp else 8.dp, CircleShape, ambientColor = Color.Black, spotColor = if (pressed) TvAccent else Color.Black)
            .clip(CircleShape)
            .background(Brush.verticalGradient(fill))
            .border(1.dp, Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.22f), Color.White.copy(alpha = 0.02f))), CircleShape)
            .pointerInput(repeat) {
                coroutineScope {
                    awaitEachGesture {
                        awaitFirstDown()
                        pressed = true
                        current()
                        fb.press(view)
                        val job = if (repeat) launch {
                            delay(400)
                            while (isActive) {
                                current()
                                fb.tick(view)
                                delay(140)
                            }
                        } else null
                        waitForUpOrCancellation()
                        job?.cancel()
                        pressed = false
                    }
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            icon, description,
            Modifier.size((size * 0.46f).dp),
            tint = when {
                pressed -> cs.onPrimary
                tint != null -> tint
                primary -> Color.White
                else -> cs.onSurface
            },
        )
    }
}

/** Botón grande con su nombre debajo (atrás, inicio, silencio). */
@Composable
private fun LabeledTvButton(icon: ImageVector, label: String, fb: Feedback, primary: Boolean = false, action: () -> Unit) {
    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        TvButton(icon, label, fb, size = 62, primary = primary, action = action)
        Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Botón doble "− ETIQUETA +" como el de volumen o canal de un control. */
@Composable
private fun Rocker(label: String, fb: Feedback, modifier: Modifier, onMinus: () -> Unit, onPlus: () -> Unit) {
    val cs = MaterialTheme.colorScheme
    Row(
        modifier
            .height(60.dp)
            .clip(CircleShape)
            .background(Brush.verticalGradient(listOf(cs.surfaceContainerHigh, cs.surfaceContainer)))
            .border(1.dp, Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.10f), Color.Transparent)), CircleShape)
            .padding(horizontal = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        TvButton(Icons.Default.Remove, "$label menos", fb, size = 46, repeat = true, action = onMinus)
        Text(
            label,
            Modifier.weight(1f),
            style = MaterialTheme.typography.labelLarge,
            fontWeight = FontWeight.Bold,
            color = cs.onSurfaceVariant,
            maxLines = 1,
            textAlign = androidx.compose.ui.text.style.TextAlign.Center,
        )
        TvButton(Icons.Default.Add, "$label más", fb, size = 46, repeat = true, action = onPlus)
    }
}

/** Tarjeta de app con el color de la marca, brillo arriba y la inicial en un círculo. */
@Composable
private fun AppTile(label: String, color: Color, fb: Feedback, modifier: Modifier, onClick: () -> Unit) {
    val view = LocalView.current
    val current by rememberUpdatedState(onClick)
    var pressed by remember { mutableStateOf(false) }
    val scale by animateFloatAsState(if (pressed) 0.94f else 1f, spring(dampingRatio = 0.55f, stiffness = 800f), label = "app")
    val shape = RoundedCornerShape(18.dp)
    Row(
        modifier
            .height(56.dp)
            .graphicsLayer { scaleX = scale; scaleY = scale }
            .shadow(if (pressed) 2.dp else 10.dp, shape, ambientColor = color, spotColor = color)
            .clip(shape)
            .background(Brush.linearGradient(listOf(lerpColor(color, Color.White, 0.18f), color, lerpColor(color, Color.Black, 0.35f))))
            .border(1.dp, Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.35f), Color.White.copy(alpha = 0.04f))), shape)
            // brillo diagonal suave arriba a la izquierda
            .drawBehind {
                drawCircle(Color.White.copy(alpha = 0.10f), size.height * 1.1f, Offset(size.width * 0.12f, -size.height * 0.35f))
            }
            .pointerInput(Unit) {
                awaitEachGesture {
                    awaitFirstDown()
                    pressed = true
                    fb.press(view)
                    val up = waitForUpOrCancellation()
                    pressed = false
                    if (up != null) current()
                }
            }
            .padding(horizontal = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        Text(
            label,
            color = Color.White,
            fontWeight = FontWeight.Bold,
            style = MaterialTheme.typography.labelLarge,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

private fun lerpColor(a: Color, b: Color, t: Float) = Color(
    red = a.red + (b.red - a.red) * t,
    green = a.green + (b.green - a.green) * t,
    blue = a.blue + (b.blue - a.blue) * t,
    alpha = 1f,
)
