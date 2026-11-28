package com.mousepc.app.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Link
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.mousepc.app.tv.AndroidTvRemote
import com.mousepc.app.tv.TvDiscovery
import com.mousepc.app.tv.TvState

/** Parte de la pantalla de inicio para conectarse a una Android TV / Google TV. */
@Composable
fun TvConnectPane(tv: AndroidTvRemote, discovery: TvDiscovery) {
    var host by remember { mutableStateOf(tv.lastHost) }
    var name by remember { mutableStateOf(tv.lastName) }
    val focus = LocalFocusManager.current

    LaunchedEffect(Unit) { discovery.start() }

    val busy = tv.state == TvState.CONNECTING || tv.state == TvState.WAITING_CODE || tv.state == TvState.CHECKING_CODE

    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Televisores en tu red", style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
            if (discovery.searching) {
                CircularProgressIndicator(Modifier.padding(12.dp).size(22.dp), strokeWidth = 2.dp)
            } else {
                IconButton(onClick = { discovery.start() }) { Icon(Icons.Default.Refresh, "Buscar de nuevo") }
            }
        }
        if (discovery.found.isEmpty() && !discovery.searching) {
            Text(
                "No se encontró ninguna. Enciende la TV y conéctala a la misma WiFi, o escribe su IP " +
                    "(en la TV: Ajustes → Red e Internet → tu WiFi).",
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        discovery.found.forEach { t ->
            val selected = host == t.host
            Card(
                onClick = { host = t.host; name = t.name },
                colors = CardDefaults.cardColors(
                    containerColor = if (selected) MaterialTheme.colorScheme.primaryContainer
                    else MaterialTheme.colorScheme.surfaceContainerHigh,
                ),
            ) {
                ListItem(
                    colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                    leadingContent = { Icon(Icons.Default.Tv, null, tint = Color(0xFF69F0AE)) },
                    headlineContent = { Text(t.name) },
                    supportingContent = { Text(t.host) },
                )
            }
        }
        Spacer(Modifier.height(4.dp))
        OutlinedTextField(
            value = host,
            onValueChange = { host = it; name = "" },
            label = { Text("IP de la TV") },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
            keyboardActions = KeyboardActions(onGo = { focus.clearFocus(); tv.connect(host, name) }),
            modifier = Modifier.fillMaxWidth(),
        )
        if (tv.state == TvState.ERROR) tv.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        Button(
            onClick = { focus.clearFocus(); tv.connect(host, name) },
            enabled = !busy && host.isNotBlank(),
            modifier = Modifier.fillMaxWidth().height(52.dp),
        ) {
            if (busy) {
                CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
                Spacer(Modifier.width(10.dp))
                Text(if (tv.state == TvState.CONNECTING) "Conectando…" else "Emparejando…")
            } else {
                Icon(Icons.Default.Link, null)
                Spacer(Modifier.width(8.dp))
                Text("Conectar a la TV")
            }
        }
        Text(
            "Funciona con Android TV y Google TV (Sony, TCL, Hisense, Philips, Xiaomi, Chromecast con Google TV…). " +
                "La primera vez la TV muestra un código para emparejar.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/** Ventana para escribir el código de la TV (se muestra en cualquier pestaña de la pantalla de inicio). */
@Composable
fun PairingDialog(tv: AndroidTvRemote) {
    var code by remember { mutableStateOf("") }
    val fr = remember { FocusRequester() }
    LaunchedEffect(Unit) { fr.requestFocus() }
    val checking = tv.state == TvState.CHECKING_CODE
    AlertDialog(
        onDismissRequest = {},
        icon = { Icon(Icons.Default.Tv, null) },
        title = { Text("Código de la TV") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text("Escribe el código de 6 caracteres que apareció en la pantalla de ${tv.tvName}.")
                OutlinedTextField(
                    value = code,
                    onValueChange = { v -> code = v.uppercase().filter { it in "0123456789ABCDEF" }.take(6) },
                    singleLine = true,
                    enabled = !checking,
                    textStyle = MaterialTheme.typography.headlineMedium.copy(
                        fontFamily = FontFamily.Monospace,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = 6.sp,
                        textAlign = TextAlign.Center,
                    ),
                    keyboardOptions = KeyboardOptions(
                        capitalization = KeyboardCapitalization.Characters,
                        keyboardType = KeyboardType.Ascii,
                        autoCorrectEnabled = false,
                        imeAction = ImeAction.Done,
                    ),
                    keyboardActions = KeyboardActions(onDone = { if (code.length == 6) tv.submitCode(code) }),
                    modifier = Modifier.fillMaxWidth().focusRequester(fr),
                )
                tv.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            }
        },
        confirmButton = {
            Button(onClick = { tv.submitCode(code) }, enabled = code.length == 6 && !checking) {
                if (checking) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp) else Text("Emparejar")
            }
        },
        dismissButton = { TextButton(onClick = { tv.cancelPairing() }) { Text("Cancelar") } },
    )
}
