import type { ClientMsg } from './protocol/ClientMsg'
import type { ServerMsg } from './protocol/ServerMsg'
import type { Dnd5eEvent } from './protocol/dnd5e/Dnd5eEvent'
import type { Dnd5eMsg } from './protocol/dnd5e/Dnd5eMsg'

/** Намерение для сервера: сообщение ядра или игровой системы мира (пока только D&D 5e). */
export type Intent = ClientMsg | Dnd5eMsg

/** Сообщение от сервера: событие ядра или игровой системы мира. */
export type Incoming = ServerMsg | Dnd5eEvent
