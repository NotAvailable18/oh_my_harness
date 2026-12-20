package com.moh.companion.ui.pairing

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.material3.Surface
import com.moh.companion.net.PinnedTls
import com.moh.companion.pairing.PairingResult
import com.moh.companion.ui.LocalAppContainer
import kotlinx.coroutines.launch

private val HOST_PATTERN = Regex("[A-Za-z0-9.\\-:\\[\\]]+")

/** Ручной ввод: адрес, порт, 6-значный код и отпечаток (16 hex с экрана ПК). */
@Composable
fun ManualPairScreen(onBack: () -> Unit) {
    val container = LocalAppContainer.current
    val scope = rememberCoroutineScope()
    var host by rememberSaveable { mutableStateOf("") }
    var port by rememberSaveable { mutableStateOf("8787") }
    var code by rememberSaveable { mutableStateOf("") }
    var fingerprint by rememberSaveable { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    val portValue = port.toIntOrNull()
    val hostOk = host.isNotEmpty() && HOST_PATTERN.matches(host)
    val portOk = portValue != null && portValue in 1..65535
    val codeOk = code.length == 6
    val fpOk = PinnedTls.isValidPin(fingerprint)
    val canSubmit = hostOk && portOk && codeOk && fpOk && !busy

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Ручной ввод") },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Назад")
                    }
                },
            )
        },
    ) { padding ->
        Column(
            Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(16.dp)
                .verticalScroll(rememberScrollState()),
        ) {
            OutlinedTextField(
                value = host,
                onValueChange = { host = it.trim() },
                label = { Text("Адрес ПК") },
                placeholder = { Text("192.168.1.10") },
                singleLine = true,
                isError = host.isNotEmpty() && !hostOk,
                keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = KeyboardType.Uri),
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = port,
                onValueChange = { port = it.filter(Char::isDigit).take(5) },
                label = { Text("Порт") },
                singleLine = true,
                isError = !portOk,
                keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = KeyboardType.Number),
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = code,
                onValueChange = { code = it.filter(Char::isDigit).take(6) },
                label = { Text("6-значный код") },
                singleLine = true,
                isError = code.isNotEmpty() && !codeOk,
                keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = KeyboardType.Number),
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = fingerprint,
                onValueChange = { raw ->
                    fingerprint = raw.filter { c -> c in '0'..'9' || c.lowercaseChar() in 'a'..'f' }
                        .lowercase()
                        .take(64)
                },
                label = { Text("Отпечаток") },
                supportingText = { Text("16 символов с экрана ПК (полный отпечаток тоже подходит)") },
                singleLine = true,
                isError = fingerprint.isNotEmpty() && !fpOk,
                keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = KeyboardType.Ascii),
                modifier = Modifier.fillMaxWidth(),
            )
            error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(top = 12.dp)) }
            Button(
                enabled = canSubmit,
                modifier = Modifier.fillMaxWidth().padding(top = 16.dp),
                onClick = {
                    val portNumber = portValue ?: return@Button
                    busy = true
                    error = null
                    scope.launch {
                        when (val result = container.pairingController.pair(host, portNumber, code, fingerprint)) {
                            PairingResult.Success -> busy = false
                            is PairingResult.Failed -> {
                                error = result.message
                                busy = false
                            }
                        }
                    }
                },
            ) {
                Text(if (busy) "Подключение…" else "Подключить")
            }
        }
    }
}
