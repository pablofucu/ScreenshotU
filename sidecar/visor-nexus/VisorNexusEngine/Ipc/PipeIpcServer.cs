// Dual Named Pipe IPC server:
//   \\.\pipe\<base>-rpc : synchronous request/response JSON-RPC 2.0 (NDJSON)
//   \\.\pipe\<base>-evt : unidirectional push events from sidecar to host (NDJSON)
// Using two pipes eliminates Win32 synchronous duplex read/write deadlocks.
// SPDX-License-Identifier: GPL-3.0-or-later

using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.IO.Pipes;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;

namespace VisorNexusEngine.Ipc
{
    public sealed class PipeIpcServer : IDisposable
    {
        private readonly string _rpcPipeName;
        private readonly string _evtPipeName;
        private readonly Func<RpcRequest, CancellationToken, Task<object>> _handler;
        private readonly CancellationTokenSource _cts = new();
        private readonly BlockingCollection<string> _eventQueue = new(boundedCapacity: 256);
        private Task _rpcLoop;
        private Task _evtLoop;

        public PipeIpcServer(string basePipeName, Func<RpcRequest, CancellationToken, Task<object>> handler)
        {
            if (string.IsNullOrWhiteSpace(basePipeName))
                throw new ArgumentException("Pipe name is required.", nameof(basePipeName));

            _rpcPipeName = basePipeName + "-rpc";
            _evtPipeName = basePipeName + "-evt";
            _handler = handler ?? throw new ArgumentNullException(nameof(handler));
        }

        public void Start()
        {
            _rpcLoop = Task.Run(() => RunRpcLoopAsync(_cts.Token));
            _evtLoop = Task.Run(() => RunEventLoopAsync(_cts.Token));
        }

        public void EmitEvent(string eventName, object data)
        {
            if (_cts.IsCancellationRequested || _eventQueue.IsAddingCompleted) return;
            var env = new EventEnvelope
            {
                Event = eventName,
                Ts = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(),
                Data = data
            };
            string line = JsonSerializer.Serialize(env, IpcJson.Options);
            // Non-blocking enqueue: drop oldest if consumer is stalled to keep engine real-time.
            if (!_eventQueue.TryAdd(line))
            {
                _eventQueue.TryTake(out _);
                _eventQueue.TryAdd(line);
            }
        }

        public async Task WaitForExitAsync()
        {
            var tasks = new List<Task>();
            if (_rpcLoop != null) tasks.Add(_rpcLoop);
            if (_evtLoop != null) tasks.Add(_evtLoop);
            if (tasks.Count > 0) await Task.WhenAll(tasks).ConfigureAwait(false);
        }

        public void RequestStop()
        {
            if (!_cts.IsCancellationRequested)
            {
                _cts.Cancel();
                _eventQueue.CompleteAdding();
            }
        }

        private async Task RunRpcLoopAsync(CancellationToken ct)
        {
            while (!ct.IsCancellationRequested)
            {
                using var server = new NamedPipeServerStream(
                    _rpcPipeName,
                    PipeDirection.InOut,
                    1,
                    PipeTransmissionMode.Byte,
                    PipeOptions.Asynchronous | PipeOptions.CurrentUserOnly);

                try
                {
                    await server.WaitForConnectionAsync(ct).ConfigureAwait(false);
                }
                catch (OperationCanceledException) { break; }
                catch (IOException) { continue; }

                using var reader = new StreamReader(server, new UTF8Encoding(false), detectEncodingFromByteOrderMarks: false, bufferSize: 4096, leaveOpen: true);
                using var writer = new StreamWriter(server, new UTF8Encoding(false), bufferSize: 4096, leaveOpen: true) { AutoFlush = true, NewLine = "\n" };

                while (!ct.IsCancellationRequested && server.IsConnected)
                {
                    string line;
                    try
                    {
                        line = await reader.ReadLineAsync(ct).ConfigureAwait(false);
                    }
                    catch (OperationCanceledException) { break; }
                    catch (IOException) { break; }

                    if (line == null) break;
                    if (string.IsNullOrWhiteSpace(line)) continue;

                    RpcResponse resp = await HandleLineAsync(line, ct).ConfigureAwait(false);
                    string outJson = JsonSerializer.Serialize(resp, IpcJson.Options);
                    try
                    {
                        await writer.WriteLineAsync(outJson).ConfigureAwait(false);
                    }
                    catch (IOException) { break; }
                }
            }
        }

        private async Task<RpcResponse> HandleLineAsync(string line, CancellationToken ct)
        {
            RpcRequest req;
            try
            {
                req = JsonSerializer.Deserialize<RpcRequest>(line, IpcJson.Options);
                if (req == null || string.IsNullOrWhiteSpace(req.Method))
                {
                    return new RpcResponse { Error = new RpcError { Code = -32600, Message = "Invalid request." } };
                }
            }
            catch (JsonException ex)
            {
                return new RpcResponse { Error = new RpcError { Code = -32700, Message = "Parse error: " + ex.Message } };
            }

            try
            {
                object result = await _handler(req, ct).ConfigureAwait(false);
                return new RpcResponse { Id = req.Id, Result = result };
            }
            catch (KeyNotFoundException ex)
            {
                return new RpcResponse { Id = req.Id, Error = new RpcError { Code = -32601, Message = ex.Message } };
            }
            catch (ArgumentException ex)
            {
                return new RpcResponse { Id = req.Id, Error = new RpcError { Code = -32602, Message = ex.Message } };
            }
            catch (Exception ex)
            {
                return new RpcResponse { Id = req.Id, Error = new RpcError { Code = -32000, Message = ex.Message } };
            }
        }

        private async Task RunEventLoopAsync(CancellationToken ct)
        {
            while (!ct.IsCancellationRequested)
            {
                using var server = new NamedPipeServerStream(
                    _evtPipeName,
                    PipeDirection.Out,
                    1,
                    PipeTransmissionMode.Byte,
                    PipeOptions.Asynchronous | PipeOptions.CurrentUserOnly);

                try
                {
                    await server.WaitForConnectionAsync(ct).ConfigureAwait(false);
                }
                catch (OperationCanceledException) { break; }
                catch (IOException) { continue; }

                using var writer = new StreamWriter(server, new UTF8Encoding(false), bufferSize: 4096, leaveOpen: true) { AutoFlush = true, NewLine = "\n" };

                try
                {
                    while (!ct.IsCancellationRequested && server.IsConnected)
                    {
                        if (_eventQueue.TryTake(out string line, millisecondsTimeout: 250, cancellationToken: ct))
                        {
                            await writer.WriteLineAsync(line).ConfigureAwait(false);
                        }
                    }
                }
                catch (OperationCanceledException) { break; }
                catch (IOException) { /* client disconnected, wait for reconnect */ }
            }
        }

        public void Dispose()
        {
            RequestStop();
            _cts.Dispose();
            _eventQueue.Dispose();
        }
    }
}
