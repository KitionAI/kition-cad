/** The development host (dev.html): opens `public/sample/Sample.dxf`, or a file chosen in the page. */
import { startDevHost } from '@kition/base/dev-host'

startDevHost({ sample: './sample/Sample.dxf' })
