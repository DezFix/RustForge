// Состояние «Врат» мастера: одно на приложение, его видят главная и стол.
import type { GateStatus } from '../protocol/GateStatus'
import type { PlayerInfo } from '../protocol/PlayerInfo'
import { gateClose, gateOpen, gateStatus, onPlayers, qrSvg } from './api'

class Gate {
  status = $state<GateStatus | null>(null)
  players = $state<PlayerInfo[]>([])
  port = $state(7777)
  password = $state('')
  iface = $state('')
  qr = $state('')
  busy = $state(false)
  error = $state('')
  /** Открытое окно: врата или приглашение. */
  window = $state<'gate' | 'invite' | null>(null)

  running = $derived(this.status?.running ?? false)
  url = $derived(this.iface ? `http://${this.iface}:${this.status?.port ?? this.port}` : '')

  private started = false

  /** Первый вызов подтягивает состояние и подписывается на список игроков. */
  start() {
    if (this.started) return
    this.started = true
    gateStatus().then((s) => this.apply(s), (e) => (this.error = String(e)))
    onPlayers((p) => (this.players = p))
  }

  private apply(s: GateStatus) {
    this.status = s
    this.players = s.players
    this.port = s.port
    this.password = s.password
    if (!s.interfaces.some((i) => i.ip === this.iface)) this.iface = s.interfaces[0]?.ip ?? ''
    this.refreshQr()
  }

  refreshQr() {
    const url = this.url
    if (this.running && url) qrSvg(url).then((svg) => (this.qr = svg))
    else this.qr = ''
  }

  async toggle() {
    this.busy = true
    this.error = ''
    try {
      this.apply(this.running ? await gateClose() : await gateOpen(this.port, this.password.trim()))
    } catch (e) {
      this.error = String(e)
    } finally {
      this.busy = false
    }
  }
}

export const gate = new Gate()
