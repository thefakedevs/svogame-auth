import assert from 'node:assert/strict'
import test from 'node:test'
import { createLatestTaskGate } from '../src/components/admin/reports/latestTaskGate.js'

function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (cause: unknown) => void
  const promise = new Promise<T>((resolvePromise, rejectPromise) => {
    resolve = resolvePromise
    reject = rejectPromise
  })
  return { promise, resolve, reject }
}

test('double click создаёт только один запрос и освобождает блокировку', async () => {
  const gate = createLatestTaskGate()
  const first = deferred<string>()
  let calls = 0
  const running = gate.run(() => {
    calls += 1
    return first.promise
  })
  const second = await gate.run(() => {
    calls += 1
    return Promise.resolve('second')
  })

  assert.deepEqual(second, { status: 'locked' })
  assert.equal(calls, 1)
  assert.equal(gate.isLocked(), true)
  first.resolve('first')
  assert.deepEqual(await running, { status: 'completed', value: 'first' })
  assert.equal(gate.isLocked(), false)
})

test('invalidate при смене карточки или токена делает старый ответ stale', async () => {
  const gate = createLatestTaskGate()
  const oldRequest = deferred<string>()
  const newRequest = deferred<string>()
  const oldResult = gate.run(() => oldRequest.promise)

  gate.invalidate()
  const newResult = gate.run(() => newRequest.promise)
  oldRequest.resolve('old')
  assert.deepEqual(await oldResult, { status: 'stale' })
  assert.equal(gate.isLocked(), true, 'old finally must not unlock the new request')

  newRequest.resolve('new')
  assert.deepEqual(await newResult, { status: 'completed', value: 'new' })
  assert.equal(gate.isLocked(), false)
})

test('invalidate абортит активный signal и разрешает повторное скачивание', async () => {
  const gate = createLatestTaskGate()
  let activeSignal: AbortSignal | undefined
  const running = gate.run((signal) => {
    activeSignal = signal
    return new Promise<string>((_, reject) => {
      signal.addEventListener('abort', () => reject(new DOMException('Aborted', 'AbortError')), { once: true })
    })
  })

  gate.invalidate()
  assert.equal(activeSignal?.aborted, true)
  assert.deepEqual(await running, { status: 'stale' })
  assert.equal(gate.isLocked(), false)
  assert.deepEqual(await gate.run(() => Promise.resolve('retry')), {
    status: 'completed',
    value: 'retry',
  })
})

test('ошибка видна текущему запросу и позволяет повторить', async () => {
  const gate = createLatestTaskGate()
  const error = new Error('network')
  const failed = await gate.run(() => Promise.reject(error))
  assert.deepEqual(failed, { status: 'error', error })
  assert.equal(gate.isLocked(), false)
  assert.deepEqual(await gate.run(() => Promise.resolve('retry')), {
    status: 'completed',
    value: 'retry',
  })
})
