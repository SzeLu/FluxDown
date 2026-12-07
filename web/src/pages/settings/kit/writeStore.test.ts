import { describe, expect, test } from 'bun:test'
import { resolveDaemonOverlay } from './writeStore'

describe('resolveDaemonOverlay', () => {
  test('无覆盖值返回 undefined', () => {
    expect(resolveDaemonOverlay(undefined, '1', '2')).toBeUndefined()
  })

  test('快照未动或已追上覆盖值时保留覆盖', () => {
    expect(resolveDaemonOverlay('5', '1', '1')).toBe('5')
    expect(resolveDaemonOverlay('5', '1', '5')).toBe('5')
    expect(resolveDaemonOverlay('5', '1', undefined)).toBe('5')
  })

  test('快照被外部改成第三个值时覆盖作废', () => {
    expect(resolveDaemonOverlay('5', '1', '9')).toBeUndefined()
  })
})
