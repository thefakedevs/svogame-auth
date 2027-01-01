export type LatestTaskResult<T> =
  | { status: 'completed'; value: T }
  | { status: 'error'; error: unknown }
  | { status: 'stale' }
  | { status: 'locked' }

export interface LatestTaskGate {
  isLocked(): boolean
  invalidate(): void
  run<T>(task: (signal: AbortSignal) => Promise<T>): Promise<LatestTaskResult<T>>
}

export function createLatestTaskGate(): LatestTaskGate {
  let generation = 0
  let locked = false
  let activeController: AbortController | null = null

  return {
    isLocked() {
      return locked
    },
    invalidate() {
      generation += 1
      locked = false
      activeController?.abort()
      activeController = null
    },
    async run<T>(task: (signal: AbortSignal) => Promise<T>): Promise<LatestTaskResult<T>> {
      if (locked) return { status: 'locked' }
      const ownGeneration = generation
      const controller = new AbortController()
      activeController = controller
      locked = true
      try {
        const value = await task(controller.signal)
        return ownGeneration === generation
          ? { status: 'completed', value }
          : { status: 'stale' }
      } catch (error) {
        return ownGeneration === generation
          ? { status: 'error', error }
          : { status: 'stale' }
      } finally {
        if (ownGeneration === generation) {
          locked = false
          if (activeController === controller) activeController = null
        }
      }
    },
  }
}
