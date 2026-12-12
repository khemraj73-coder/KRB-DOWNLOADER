# छिटो सुरुवात

## Windows Desktop App

1. Windows 10/11 मा Python 3.12 वा नयाँ संस्करण स्थापना गर्नुहोस्।
2. Repository clone/download गर्नुहोस्।
3. `install.bat` चलाउनुहोस्। यसले virtual environment र आवश्यक GUI/development प्याकेज स्थापना गर्छ।
4. `run.bat` चलाएर Desktop UI खोल्नुहोस्।
5. **लिङ्क थप्नुहोस्** चयन गरी अनुमति भएको प्रत्यक्ष HTTP/HTTPS फाइल URL राख्नुहोस्।
6. डाउनलोड फोल्डर छानेर डाउनलोड सुरु गर्नुहोस्।

## CLI

```bat
.venv\Scripts\python.exe -m krb_downloader --help
.venv\Scripts\python.exe -m krb_downloader https://example.org/file.zip -o "%USERPROFILE%\Downloads"
```

## विकास परीक्षण

```bat
.venv\Scripts\python.exe -m pytest
.venv\Scripts\python.exe -m ruff check .
.venv\Scripts\python.exe scripts\check_licenses.py
```

यो परियोजना अझै पूर्व-रिलिज अवस्थामा छ। डाउनलोडको अधिकार र वेबसाइटका सर्त जाँच्नुहोस्। DRM वा पहुँच नियन्त्रण छल्न प्रयोग नगर्नुहोस्।
