package com.mousepc.app.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Circle
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.mousepc.app.MousePcApp
import com.mousepc.app.SavedDevice

/**
 * Título de la barra superior: muestra el equipo conectado y, al tocarlo, deja cambiar a otro
 * PC o TV de los que ya se usaron, o volver a buscar uno nuevo.
 */
@Composable
fun DeviceSwitcher(name: String, connected: Boolean, current: SavedDevice?) {
    val app = LocalContext.current.applicationContext as MousePcApp
    val cs = MaterialTheme.colorScheme
    var open by remember { mutableStateOf(false) }
    val arrow by animateFloatAsState(if (open) 180f else 0f, label = "arrow")

    Box {
    Row(
        Modifier
            .clip(RoundedCornerShape(14.dp))
            .clickable { open = true }
            .padding(horizontal = 6.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Default.Circle, null, Modifier.size(10.dp), tint = if (connected) Color(0xFF69F0AE) else Color(0xFFFF5252))
        Spacer(Modifier.width(8.dp))
        Text(name, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
        Icon(Icons.Default.ExpandMore, "Cambiar de equipo", Modifier.rotate(arrow), tint = cs.onSurfaceVariant)
    }

    DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
        val pcs = app.devices.list.filter { !it.isTv }
        val tvs = app.devices.list.filter { it.isTv }
        @Composable
        fun section(title: String, items: List<SavedDevice>) {
            if (items.isEmpty()) return
            Text(
                title,
                Modifier.padding(start = 16.dp, top = 8.dp, bottom = 4.dp),
                style = MaterialTheme.typography.labelMedium,
                color = cs.primary,
                fontWeight = FontWeight.Bold,
            )
            items.forEach { d ->
                val isCurrent = current != null && current.kind == d.kind && current.host == d.host
                DropdownMenuItem(
                    leadingIcon = {
                        Icon(
                            if (d.isTv) Icons.Default.Tv else Icons.Default.Computer, null,
                            tint = if (isCurrent) cs.primary else cs.onSurfaceVariant,
                        )
                    },
                    text = {
                        Column(verticalArrangement = Arrangement.spacedBy(1.dp)) {
                            Text(d.name.ifBlank { d.host }, maxLines = 1, overflow = TextOverflow.Ellipsis,
                                fontWeight = if (isCurrent) FontWeight.SemiBold else FontWeight.Normal)
                            if (d.name.isNotBlank() && d.name != d.host) {
                                Text(d.host, style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
                            }
                        }
                    },
                    trailingIcon = {
                        if (isCurrent) {
                            Icon(Icons.Default.Check, "Conectado", tint = cs.primary)
                        } else {
                            IconButton(onClick = { app.devices.forget(d) }, Modifier.size(32.dp)) {
                                Icon(Icons.Default.Close, "Olvidar", Modifier.size(18.dp), tint = cs.onSurfaceVariant)
                            }
                        }
                    },
                    onClick = {
                        open = false
                        if (!isCurrent) app.switchTo(d)
                    },
                )
            }
        }
        section("Computadoras", pcs)
        section("Televisores", tvs)
        if (pcs.isNotEmpty() || tvs.isNotEmpty()) HorizontalDivider(Modifier.padding(vertical = 4.dp))
        DropdownMenuItem(
            leadingIcon = { Icon(Icons.Default.Add, null) },
            text = { Text("Conectar otro equipo…") },
            onClick = {
                open = false
                app.disconnectAll()
            },
        )
    }
    }
}
