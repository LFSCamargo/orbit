/* Regression probe for RE9's Media Foundation SourceReader startup failure. */
#define COBJMACROS
#include <windows.h>
#include <mfapi.h>
#include <mfidl.h>
#include <mfreadwrite.h>
#include <stdio.h>

int main(void)
{
    IMFSourceReader *reader = NULL;
    IMFSample *sample = NULL;
    DWORD index, flags;
    LONGLONG timestamp;
    HRESULT hr = CoInitializeEx(NULL, COINIT_MULTITHREADED);
    if (SUCCEEDED(hr)) hr = MFStartup(MF_VERSION, MFSTARTUP_FULL);
    if (SUCCEEDED(hr)) hr = MFCreateSourceReaderFromURL(L"sample.mp4", NULL, &reader);
    if (SUCCEEDED(hr))
        hr = IMFSourceReader_ReadSample(reader, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
                                        0, &index, &flags, &timestamp, &sample);
    printf("SourceReader HRESULT %08lx, sample present %d\n", (unsigned long)hr, sample != NULL);
    return FAILED(hr) || !sample;
}
