package com.moh.companion.ui.chat

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import com.moh.companion.net.dto.ContextReport
import com.moh.companion.net.dto.SessionMetrics
import java.util.Locale

/**
 * Нижняя панель метрик: контекст, токены, скорость, сессия. Плитка открывает подробный лист.
 * Скрыта, пока в сессии нет завершённых ходов (как в ui-mobile).
 */
@Composable
fun ChatMetricsBar(
    metrics: SessionMetrics,
    report: ContextReport?,
    running: Boolean,
    liveRate: Double,
    onTile: (MetricTile) -> Unit,
    modifier: Modifier = Modifier,
) {
    val ctx = ChatLogic.contextStat(metrics, report)
    val total = metrics.promptTokens + metrics.completionTokens
    val cache = ChatLogic.cachePercent(metrics.promptTokens, metrics.cachedTokens)
    val lastRate = metrics.lastTurn?.let { ChatLogic.turnRate(it) } ?: 0.0
    val liveNow = running && liveRate > 0.0
    Surface(
        color = MaterialTheme.colorScheme.surfaceContainer,
        modifier = modifier.fillMaxWidth(),
    ) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp)) {
            MetricCell(label = "контекст", onClick = { onTile(MetricTile.CONTEXT) }, modifier = Modifier.weight(1f)) {
                LinearProgressIndicator(
                    progress = { ctx.percent / 100f },
                    modifier = Modifier.fillMaxWidth(),
                )
                Text("${ctx.percent}%", style = MaterialTheme.typography.labelSmall)
            }
            MetricCell(label = "токены", onClick = { onTile(MetricTile.TOKENS) }, modifier = Modifier.weight(1f)) {
                Text(
                    text = ChatFormat.tokens(total),
                    style = MaterialTheme.typography.labelLarge,
                    maxLines = 1,
                )
                if (cache > 0) {
                    Text("$cache% cache", style = MaterialTheme.typography.labelSmall)
                }
            }
            MetricCell(label = "скорость", onClick = { onTile(MetricTile.RATE) }, modifier = Modifier.weight(1f)) {
                Text(
                    text = if (liveNow) String.format(Locale.ROOT, "%.1f*", liveRate) else ChatFormat.rate(lastRate),
                    style = MaterialTheme.typography.labelLarge,
                    maxLines = 1,
                )
            }
            MetricCell(label = "сессия", onClick = { onTile(MetricTile.SESSION) }, modifier = Modifier.weight(1f)) {
                Text(
                    text = "${metrics.turns} х. · ${metrics.steps} ш.",
                    style = MaterialTheme.typography.labelLarge,
                    maxLines = 1,
                )
            }
        }
    }
}

@Composable
private fun MetricCell(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    Column(
        modifier = modifier
            .heightIn(min = 48.dp)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 6.dp, vertical = 4.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(label, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        content()
    }
}
