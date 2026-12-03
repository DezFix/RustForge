// Команды приложения мастера (Rust, app/src-tauri/src/gate.rs).
import { backend } from './backend'
import type { GateStatus } from '../protocol/GateStatus'
import type { PlayerInfo } from '../protocol/PlayerInfo'

export const gateStatus = () => backend.invoke<GateStatus>('gate_status')
export const gateOpen = (port: number, password: string) =>
  backend.invoke<GateStatus>('gate_open', { port, password })
export const gateClose = () => backend.invoke<GateStatus>('gate_close')
export const qrSvg = (text: string) => backend.invoke<string>('qr_svg', { text })

export const onPlayers = (cb: (players: PlayerInfo[]) => void) =>
  backend.listen<PlayerInfo[]>('gate://players', cb)
