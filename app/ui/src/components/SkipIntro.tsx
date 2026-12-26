import { useActions, useSkipIntro } from '../hooks'

/** Past the opening of an episode, for files whose chapters say where it is. */
export function SkipIntro() {
  const { skipIntro } = useActions()
  return useSkipIntro() && <button type="button" className="button skip-intro" data-solid onClick={skipIntro}>Skip intro</button>
}
